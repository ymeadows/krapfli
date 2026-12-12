//! The serializer: IR to RFC 7932 bytes, with exact bit cost accounting.
//!
//! Every bit goes through a [`BitSink`]; costing a meta-block runs the same
//! code with a [`BitCounter`], so reported costs equal written bits exactly.

pub(crate) mod code_table;
pub(crate) mod context_map;
pub mod histogram;
pub(crate) mod plan;
pub(crate) mod symbols;
pub mod walk;
pub(crate) mod write;

use crate::bit_writer::{BitCounter, BitSink, BitWriter, Category};
use crate::checked;
use crate::error::{Error, Limits};
use crate::interpret::{MetaBlockTrace, execute};
use crate::ir::{CompressedMetaBlock, MetaBlock, Stream};
pub use crate::prefix::CodeEffort;
pub use histogram::Histograms;
use plan::{Plan, plan_built, plan_codes, plan_kept};
use symbols::TypeOrder;
pub use walk::MetaBlockEnv;
use write::{mlen_nibbles, write_compressed, write_uncompressed, write_window_bits};

/// Serializer options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SerializeOptions {
    /// Reuse the prefix codes stored in the IR when they can code the data.
    pub keep_codes: bool,
    /// Store a compressed meta-block uncompressed when that is smaller and
    /// leaves the distance cache unchanged.
    pub allow_uncompressed: bool,
    /// Rounds of re-planning with the previous round's codes (each round
    /// re-chooses free symbols, then rebuilds optimal codes).
    pub refine_rounds: u8,
    /// Effort spent on prefix code lengths and on encoding code lengths,
    /// context maps, and block switches. Above [`CodeEffort::Fast`], the
    /// result is never larger than with `Fast` (both are computed).
    pub code_effort: CodeEffort,
}

impl SerializeOptions {
    /// The strongest (slowest) settings, meant for final serialization.
    #[must_use]
    pub fn strongest() -> Self {
        Self {
            keep_codes: true,
            allow_uncompressed: true,
            refine_rounds: 4,
            code_effort: CodeEffort::Search,
        }
    }
}

impl Default for SerializeOptions {
    fn default() -> Self {
        Self {
            keep_codes: true,
            allow_uncompressed: true,
            refine_rounds: 2,
            code_effort: CodeEffort::Fast,
        }
    }
}

/// Bits of a compressed meta-block by category; `total()` is exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CostBreakdown {
    /// Meta-block header, block type counts, first block counts, distance
    /// parameters, and context modes.
    pub header: u64,
    /// Prefix code definitions.
    pub prefix_codes: u64,
    /// Tree counts and context maps.
    pub context_maps: u64,
    /// Block switch commands.
    pub block_switches: u64,
    /// Literal symbols.
    pub literals: u64,
    /// Command symbols.
    pub commands: u64,
    /// Insert and copy length extra bits.
    pub command_extra: u64,
    /// Distance symbols.
    pub distances: u64,
    /// Distance extra bits.
    pub distance_extra: u64,
}

impl CostBreakdown {
    /// Total bits.
    #[must_use]
    pub fn total(&self) -> u64 {
        [
            self.header,
            self.prefix_codes,
            self.context_maps,
            self.block_switches,
            self.literals,
            self.commands,
            self.command_extra,
            self.distances,
            self.distance_extra,
        ]
        .iter()
        .fold(0u64, |a, &b| a.saturating_add(b))
    }

    fn from_counter(c: &BitCounter) -> Self {
        Self {
            header: c.count(Category::Header),
            prefix_codes: c.count(Category::PrefixCodes),
            context_maps: c.count(Category::ContextMaps),
            block_switches: c.count(Category::BlockSwitches),
            literals: c.count(Category::Literals),
            commands: c.count(Category::Commands),
            command_extra: c.count(Category::CommandExtra),
            distances: c.count(Category::Distances),
            distance_extra: c.count(Category::DistanceExtra),
        }
    }
}

fn plan_cost(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    plan: &Plan,
) -> Result<BitCounter, Error> {
    let mut counter = BitCounter::new(0);
    write_compressed(&mut counter, mb, env, plan, false)?;
    Ok(counter)
}

/// Chooses the plan the serializer uses for `mb`.
fn choose_plan(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    opts: SerializeOptions,
) -> Result<Plan, Error> {
    let fast = SerializeOptions {
        code_effort: CodeEffort::Fast,
        ..opts
    };
    let default = plan_with(mb, env, fast)?;
    if opts.code_effort == CodeEffort::Fast {
        return Ok(default);
    }
    let mut best_bits = plan_cost(mb, env, &default)?.bit_len();
    let mut best = default;
    let mut consider = |plan: Plan| -> Result<(), Error> {
        let bits = plan_cost(mb, env, &plan)?.bit_len();
        if bits < best_bits {
            best = plan;
            best_bits = bits;
        }
        Ok(())
    };
    let effort = opts.code_effort;
    if opts.keep_codes
        && let Some(codes) = &mb.codes
        && let Some(plan) = plan_kept(mb, env, codes, effort)?
    {
        consider(plan)?;
    }
    if effort == CodeEffort::Search {
        // Refine the symbol choices cheaply, then search codes once for them.
        let exact = SerializeOptions {
            code_effort: CodeEffort::Exact,
            ..opts
        };
        let choices = best_choices(mb, env, exact)?;
        consider(plan::plan_rebuilt(mb, env, &choices, effort)?)?;
        consider(choices)?;
    } else {
        consider(refined(mb, env, plan_built(mb, env, effort)?, opts)?)?;
    }
    Ok(best)
}

/// The cheapest refined plan over the initial block type symbol preferences.
fn best_choices(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    opts: SerializeOptions,
) -> Result<Plan, Error> {
    let start = plan_built(mb, env, opts.code_effort)?;
    let mut best = refined(mb, env, start, opts)?;
    let switched = [&mb.literal_split, &mb.command_split, &mb.distance_split]
        .iter()
        .any(|s| s.num_types >= 2);
    if !switched {
        return Ok(best);
    }
    let mut best_bits = plan_cost(mb, env, &best)?.bit_len();
    for order in [TypeOrder::Previous, TypeOrder::Explicit] {
        let start = plan::plan_built_ordered(mb, env, opts.code_effort, order)?;
        let plan = refined(mb, env, start, opts)?;
        let bits = plan_cost(mb, env, &plan)?.bit_len();
        if bits < best_bits {
            best = plan;
            best_bits = bits;
        }
    }
    Ok(best)
}

/// The plan of the fast path: kept codes if usable, else built and refined.
fn plan_with(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    opts: SerializeOptions,
) -> Result<Plan, Error> {
    if opts.keep_codes
        && let Some(codes) = &mb.codes
        && let Some(plan) = plan_kept(mb, env, codes, opts.code_effort)?
    {
        return Ok(plan);
    }
    refined(mb, env, plan_built(mb, env, opts.code_effort)?, opts)
}

/// Re-plans free symbol choices with the codes of `start` and rebuilds the
/// codes, for up to `opts.refine_rounds` rounds while the size shrinks.
fn refined(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    start: Plan,
    opts: SerializeOptions,
) -> Result<Plan, Error> {
    let effort = opts.code_effort;
    let mut best_bits = plan_cost(mb, env, &start)?.bit_len();
    let mut best = start;
    for _ in 0..opts.refine_rounds {
        let Some(again) = plan_kept(mb, env, &plan_codes(&best), effort)? else {
            break;
        };
        let rebuilt = plan::plan_rebuilt(mb, env, &again, effort)?;
        let bits = plan_cost(mb, env, &rebuilt)?.bit_len();
        if bits >= best_bits {
            break;
        }
        best = rebuilt;
        best_bits = bits;
    }
    Ok(best)
}

/// Exact bit cost of a compressed meta-block, as [`serialize_with`] would write it
/// (if written compressed).
///
/// `env.data` must hold the decoded output up to the end of `mb`.
///
/// # Errors
/// [`Error::InvalidIr`] if `mb` violates a structural invariant.
pub fn meta_block_cost(
    mb: &CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    opts: &SerializeOptions,
) -> Result<CostBreakdown, Error> {
    let plan = choose_plan(mb, env, *opts)?;
    Ok(CostBreakdown::from_counter(&plan_cost(mb, env, &plan)?))
}

/// Serializes a stream with default options.
///
/// # Errors
/// [`Error::InvalidIr`] (or a format error) if the stream is invalid.
pub fn serialize(stream: &Stream) -> Result<Vec<u8>, Error> {
    serialize_with(stream, &SerializeOptions::default())
}

/// Serializes a stream.
///
/// # Errors
/// [`Error::InvalidIr`] (or a format error) if the stream is invalid.
pub fn serialize_with(stream: &Stream, opts: &SerializeOptions) -> Result<Vec<u8>, Error> {
    serialize_report(stream, opts).map(|(bytes, _)| bytes)
}

/// How a meta-block of the IR was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEncoding {
    /// Written as a compressed meta-block.
    Compressed,
    /// Written as an uncompressed meta-block.
    Uncompressed,
    /// Produced no output and was omitted.
    Omitted,
}

/// What the serializer wrote for one IR meta-block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockReport {
    /// The form it was written in.
    pub encoding: BlockEncoding,
    /// Number of bits written for it.
    pub bits: u64,
}

/// Serializes a stream and reports what was written for each meta-block.
///
/// # Errors
/// As [`serialize_with`].
pub fn serialize_report(
    stream: &Stream,
    opts: &SerializeOptions,
) -> Result<(Vec<u8>, Vec<BlockReport>), Error> {
    let mut w = BitWriter::new();
    let reports = emit(&mut w, stream, *opts)?;
    Ok((w.finish(), reports))
}

/// Exact size in bits of [`serialize_with`]'s output, including the final
/// padding (always a multiple of 8).
///
/// # Errors
/// As [`serialize_with`].
pub fn stream_bits(stream: &Stream, opts: &SerializeOptions) -> Result<u64, Error> {
    let mut c = BitCounter::new(0);
    emit(&mut c, stream, *opts)?;
    Ok(c.bit_len())
}

/// Bits of an uncompressed meta-block of `len` bytes written at bit offset `pos`.
fn uncompressed_bits(pos: u64, len: u32) -> u64 {
    let header = 4u64.saturating_add(u64::from(mlen_nibbles(len)).saturating_mul(4));
    let after = pos.saturating_add(header);
    let pad = after.wrapping_neg() & 7;
    header
        .saturating_add(pad)
        .saturating_add(u64::from(len).saturating_mul(8))
}

fn emit<S: BitSink>(
    sink: &mut S,
    stream: &Stream,
    opts: SerializeOptions,
) -> Result<Vec<BlockReport>, Error> {
    let (data, traces) = execute(stream, &Limits::unlimited())?;
    sink.set_category(Category::Header);
    write_window_bits(sink, stream.window_bits);
    let last = traces.iter().rposition(|t| t.end > t.start);
    let mut closed = false;
    let mut reports = checked::with_capacity(traces.len());
    for (i, (block, trace)) in stream.meta_blocks.iter().zip(&traces).enumerate() {
        let before = sink.bit_len();
        if trace.end == trace.start {
            reports.push(BlockReport {
                encoding: BlockEncoding::Omitted,
                bits: 0,
            });
            continue;
        }
        let is_last = Some(i) == last;
        let ctx = EmitContext {
            data: &data,
            window_bits: stream.window_bits,
            opts,
        };
        let encoding = match block {
            MetaBlock::Uncompressed(bytes) => {
                write_uncompressed(sink, bytes)?;
                BlockEncoding::Uncompressed
            }
            MetaBlock::Compressed(mb) => {
                let (encoding, last) = emit_compressed(sink, mb, trace, is_last, &ctx)?;
                closed = last;
                encoding
            }
        };
        reports.push(BlockReport {
            encoding,
            bits: sink.bit_len().saturating_sub(before),
        });
    }
    if !closed {
        sink.set_category(Category::Header);
        sink.put(2, 0b11);
    }
    sink.pad_to_byte();
    Ok(reports)
}

/// Stream-wide inputs of meta-block emission.
struct EmitContext<'a> {
    data: &'a [u8],
    window_bits: u8,
    opts: SerializeOptions,
}

/// Writes a compressed IR meta-block compressed or uncompressed, whichever
/// is smaller; returns the form used and whether it was the last meta-block.
fn emit_compressed<S: BitSink>(
    sink: &mut S,
    mb: &CompressedMetaBlock,
    trace: &MetaBlockTrace,
    is_last: bool,
    ctx: &EmitContext<'_>,
) -> Result<(BlockEncoding, bool), Error> {
    let (data, opts) = (ctx.data, ctx.opts);
    let env = MetaBlockEnv {
        data,
        start: trace.start,
        window_bits: ctx.window_bits,
    };
    let plan = choose_plan(mb, &env, opts)?;
    let bytes = data
        .get(trace.start..trace.end)
        .ok_or(Error::InvalidIr("meta-block range"))?;
    if opts.allow_uncompressed && trace.cache_before == trace.cache_after {
        let pos = sink.bit_len();
        let compressed = plan_cost(mb, &env, &plan)?.bit_len();
        let len = u32::try_from(bytes.len()).map_err(|_| Error::Overflow)?;
        let raw = uncompressed_bits(pos, len);
        let (end_c, end_u) = if is_last {
            (
                checked::bytes_for_bits(pos.saturating_add(compressed)),
                checked::bytes_for_bits(pos.saturating_add(raw).saturating_add(2)),
            )
        } else {
            (pos.saturating_add(compressed), pos.saturating_add(raw))
        };
        if end_u < end_c {
            write_uncompressed(sink, bytes)?;
            return Ok((BlockEncoding::Uncompressed, false));
        }
    }
    write_compressed(sink, mb, &env, &plan, is_last)?;
    Ok((BlockEncoding::Compressed, is_last))
}

#[cfg(test)]
mod tests;

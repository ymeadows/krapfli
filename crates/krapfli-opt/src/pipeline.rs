//! The top-level optimization pipeline.
//!
//! Every compressed meta-block is optimized in stream order by alternating the
//! optimal parser ([`crate::parse`]) and the entropy-stage optimizer
//! ([`crate::entropy`]) until a round brings no exact gain or the round budget
//! of the effort tier is spent, with perturbation restarts at some tiers.
//! The meta-block structure stage ([`crate::meta`]) runs last in the tiers
//! that have it. A run at a level goes through the lower tiers first, each
//! starting from the previous result (see [`crate::tier`]); this replaced a
//! guard that ran only level 1 besides (the entropy optimizer is not
//! monotone in effort: on 1 MiB of consecutive u32 values, its level-10
//! command block split search misses a split that level 1 finds, ending
//! about 5 times larger).

use crate::budget::Budget;
use crate::checked;
use crate::dict::{DictIndex, DictTable};
use crate::entropy::{exact_bits, optimize_entropy, polish_from};
use crate::meta::Stages;
use crate::parse::{
    CostMode, DictMatcher, MatchSource, ParseConfig, SourcedInputs, build_match_table,
    cached_match_table, end_cache, meta_block_len, rebase_start_cache, reparse_from,
    reparse_sourced,
};
use crate::tier::{self, Tier};
use crate::types::{Effort, Error, Optimized, Options};
use krapfli::ir::{CompressedMetaBlock, MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions, stream_bits};
use krapfli_lz::{Config, MatchTable};
use std::sync::Arc;

/// Largest input a 16-bit window covers.
const SMALL_WINDOW_INPUT: usize = (1 << 16) - 16;

/// Effort level from which the match finder runs in exact mode.
const EXACT_MATCH_EFFORT: u32 = 100;

/// Optimizes every meta-block of `stream`, which must decode to `data`, then
/// its meta-block structure (see [`crate::meta`]), going through the tiers
/// below the effort level first (see [`tier_chain`]).
///
/// The result decodes to the same bytes and is never larger than the input
/// nor than the result of a lower level. The output is a pure function of
/// the arguments.
///
/// # Errors
///
/// Returns an error if the stream is invalid, does not decode to `data`, or an
/// optimizer fails.
pub fn optimize_stream(stream: &Stream, data: &[u8], effort: &Effort) -> Result<Stream, Error> {
    optimize_stream_with(stream, data, effort, Stages::default())
}

/// [`optimize_stream`] under the limits and choices of `options`. When the
/// deadline passes (or the cancel flag is set) no new stage, meta-block,
/// round, or restart starts, and the best valid stream so far is returned
/// with [`Optimized::stopped`] set.
///
/// # Errors
///
/// As [`optimize_stream`].
pub fn optimize_stream_with_options(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    options: &Options,
) -> Result<Optimized, Error> {
    let stages = Stages {
        structure: true,
        level_one_guard: !options.single_tier,
    };
    let budget = Budget::new(options);
    let _threads = crate::entropy::scoped_threads(options.threads);
    let out = run(stream, data, effort, stages, &budget)?;
    Ok(Optimized {
        stream: out,
        stopped: budget.stopped(),
    })
}

/// The effort levels a run at `level` goes through, in order: the top preset
/// of each lower tier (1, 5, 10, 100), then `level` itself. Running these one
/// at a time with [`Options::single_tier`], each from the previous result,
/// gives the same stream as one run at `level`.
#[must_use]
pub fn tier_chain(level: u32) -> Vec<u32> {
    tier::chain(level, 0)
}

/// [`optimize_stream`] running only the given `stages`; without the
/// level-one guard only the tier of the effort level runs.
pub(crate) fn optimize_stream_with(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    stages: Stages,
) -> Result<Stream, Error> {
    run(stream, data, effort, stages, &Budget::unlimited())
}

fn run(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    stages: Stages,
    budget: &Budget,
) -> Result<Stream, Error> {
    if effort.level == 0 || data.is_empty() {
        return Ok(stream.clone());
    }
    if krapfli::interpret(stream, &Limits::unlimited())? != data {
        return Err(Error::InvariantViolated(
            "stream does not decode to the data",
        ));
    }
    let dict: &DictIndex = match &budget.dict {
        Some(d) => d,
        None => DictIndex::shared()?,
    };
    let ctx = Ctx { dict, budget };
    let levels = if stages.level_one_guard {
        tier::chain(effort.level, 0)
    } else {
        Vec::from([effort.level])
    };
    let mut best = stream.clone();
    for level in levels {
        if budget.expired() {
            break;
        }
        best = run_tier(&best, data, &tier::at(effort, level), stages, &ctx)?;
    }
    Ok(best)
}

/// Shared inputs of the per-block pipeline.
pub(crate) struct Ctx<'a> {
    /// The static dictionary matcher.
    pub(crate) dict: &'a dyn DictMatcher,
    /// Time and memory limits.
    pub(crate) budget: &'a Budget,
}

/// One tier: the per-block pipeline, then the structure stage if the tier
/// has one. Never larger than `stream`.
fn run_tier(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    stages: Stages,
    ctx: &Ctx<'_>,
) -> Result<Stream, Error> {
    let blocks = optimize_blocks(stream, data, effort, ctx)?;
    let mut best = smaller(stream.clone(), blocks)?;
    match tier::of(effort.level).structure {
        Some(level) if stages.structure && !ctx.budget.expired() => {
            let structure = tier::at(effort, level);
            let restructured = crate::meta::restructure_with(&best, data, &structure, effort, ctx);
            best = keep_restructured(best, restructured)?;
        }
        // Without the structure stage, still try its cheapest part: the
        // 1-bit window header, which only inputs that fit a 16-bit window
        // can use.
        _ if data.len() <= SMALL_WINDOW_INPUT => {
            if let Some(lowered) = crate::meta::lower_window(&best, data) {
                best = smaller(best, lowered)?;
            }
        }
        _ => {}
    }
    let pieces = tier::of(effort.level).pieces;
    if stages.structure && !pieces.is_empty() && !ctx.budget.expired() {
        let cut = crate::meta::split_pieces(&best, data, effort, pieces, ctx);
        best = keep_restructured(best, cut)?;
    }
    Ok(best)
}

/// The result of the meta-block structure stage: `restructured` when it is
/// smaller than `best`, else `best` (no improvement is a normal outcome). An
/// error of the stage (an invalid stream, a result that does not decode to
/// the data, or a failed allocation) is returned, not hidden.
fn keep_restructured(best: Stream, restructured: Result<Stream, Error>) -> Result<Stream, Error> {
    smaller(best, restructured?)
}

/// Exact serialized size of `stream` in bytes (default serializer options).
fn bytes(stream: &Stream) -> Result<u64, Error> {
    let bits = stream_bits(stream, &SerializeOptions::default())?;
    Ok(checked::bytes_for_bits(bits))
}

/// The smaller of two streams by exact serialized size (`a` on a tie).
pub(crate) fn smaller(a: Stream, b: Stream) -> Result<Stream, Error> {
    if bytes(&b)? < bytes(&a)? {
        Ok(b)
    } else {
        Ok(a)
    }
}

/// Runs the per-block pipeline on every compressed meta-block of `stream`.
/// Once the budget expires, the remaining meta-blocks are kept as they are
/// (with their distance codes repaired for the new distance cache).
fn optimize_blocks(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    ctx: &Ctx<'_>,
) -> Result<Stream, Error> {
    let (_, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    let mut out = stream.clone();
    let window_bits = out.window_bits;
    let mut cache = krapfli::distance::DistanceCache::default().0;
    for (block, trace) in out.meta_blocks.iter_mut().zip(&traces) {
        let MetaBlock::Compressed(mb) = block else {
            continue;
        };
        let env = MetaBlockEnv {
            data,
            start: trace.start,
            window_bits,
        };
        cache = if ctx.budget.expired() {
            rebase_start_cache(mb, &env, cache)?;
            end_cache(mb, &env, cache)?
        } else {
            optimize_block(mb, &env, effort, cache, ctx)?
        };
    }
    Ok(out)
}

/// Match finder configuration for an effort level.
fn match_config(effort: &Effort) -> Config {
    if effort.level >= EXACT_MATCH_EFFORT {
        Config::exact()
    } else {
        Config::practical()
    }
}

/// The match table of a meta-block of `len` bytes, from the shared cache
/// when there is one and no memory budget.
fn match_table(
    budget: &Budget,
    env: &MetaBlockEnv<'_>,
    len: usize,
    config: Config,
) -> Result<Arc<MatchTable>, Error> {
    match &budget.tables {
        Some(cache) if budget.memory_free() => cached_match_table(cache, env, len, config),
        _ => build_match_table(env, len, config).map(Arc::new),
    }
}

/// Parser settings of a tier under the memory budget.
fn parse_config(effort: &Effort, tier: &Tier, budget: &Budget) -> ParseConfig {
    let config = ParseConfig::from_effort(&tier::at(effort, tier.parse_level));
    ParseConfig {
        label_memory: config.label_memory.min(budget.label_memory()),
        ..config
    }
}

/// Whether a meta-block is parsed more than once.
fn several_parses(tier: &Tier, config: &ParseConfig) -> bool {
    tier.rounds > 1 || tier.restarts > 0 || !tier.basins.is_empty() || config.iterations > 1
}

/// The dictionary references of every position of a meta-block of `len`
/// bytes, found once for all its parses: only when it is parsed more than
/// once and keeps its match table without a memory budget.
fn dict_table<'a>(
    ctx: &Ctx<'a>,
    env: &MetaBlockEnv<'a>,
    len: usize,
    several: bool,
) -> Result<Option<DictTable<'a>>, Error> {
    if !several || !ctx.budget.keeps_dict_table(len) {
        return Ok(None);
    }
    let end = env.start.saturating_add(len);
    // The parser reads the data up to the end of the meta-block.
    let Some(data) = env.data.get(..end) else {
        return Ok(None);
    };
    DictTable::build(ctx.dict, data, env.start..end).map(Some)
}

/// Optimizes one meta-block and returns the distance cache at its end.
pub(crate) fn optimize_block(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
    start_cache: [u32; 4],
    ctx: &Ctx<'_>,
) -> Result<[u32; 4], Error> {
    rebase_start_cache(mb, env, start_cache)?;
    let len = meta_block_len(mb, env)?;
    let table = if ctx.budget.keeps_table(len) {
        Some(match_table(ctx.budget, env, len, match_config(effort))?)
    } else {
        None
    };
    let tier = tier::of(effort.level);
    let config = parse_config(effort, &tier, ctx.budget);
    let dict_table = dict_table(ctx, env, len, several_parses(&tier, &config))?;
    let inputs = SourcedInputs {
        start_cache,
        matches: table.as_deref().map_or(
            MatchSource::Finder(match_config(effort)),
            MatchSource::Table,
        ),
        dict: Some(dict_table.as_ref().map_or(ctx.dict, |t| t)),
    };
    let step = Step {
        tier,
        entropy: tier::at(effort, tier.entropy_level),
        budget: ctx.budget,
    };
    let initial = exact_bits(mb, env)?;
    let (mut bits, mut current) = refine(mb, env, &step, (&config, &inputs), initial)?;
    for variant in restarts(effort, &tier, &config, env.start) {
        if ctx.budget.expired() {
            break;
        }
        let mut cand = mb.clone();
        let parsed = reparse_from(&mut cand, env, &variant, &inputs, current)?.bits_after;
        let polished = polish_from(&mut cand, env, &step.entropy, parsed)?;
        let (now, last) = refine(&mut cand, env, &step, (&config, &inputs), polished)?;
        if now < bits {
            *mb = cand;
            (bits, current) = (now, last);
        }
    }
    for &min_len in tier.basins {
        if ctx.budget.expired() {
            break;
        }
        let mut cand = mb.clone();
        basin_parse(&mut cand, env, (effort, min_len), (&config, &inputs), len)?;
        let polished = optimize_entropy(&mut cand, env, &step.entropy)?.bits_after;
        let (now, _) = refine(&mut cand, env, &step, (&config, &inputs), polished)?;
        if now < bits {
            *mb = cand;
            bits = now;
        }
    }
    end_cache(mb, env, start_cache)
}

/// A basin restart's first parse: `mb` re-parsed once (taken even if
/// larger) with explicit matches shorter than `min_len` removed from the
/// match frontiers (short distance codes and dictionary references stay),
/// so the refinement that follows starts from a structurally different
/// parse. On `world-atlas-2.0.2-land-110m.json` at effort 10, a minimum of
/// 8 then three ordinary rounds gained 2.3%.
fn basin_parse(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    (effort, min_len): (&Effort, u32),
    (config, inputs): (&ParseConfig, &SourcedInputs<'_>),
    len: usize,
) -> Result<(), Error> {
    let base = match_config(effort);
    let finder = Config {
        min_len: min_len.max(base.min_len),
        nice_len: base.nice_len.map(|n| n.max(min_len)),
        ..base
    };
    let table = match inputs.matches {
        MatchSource::Table(_) => Some(build_match_table(env, len, finder)?),
        MatchSource::Finder(_) => None,
    };
    let restricted = SourcedInputs {
        matches: table
            .as_ref()
            .map_or(MatchSource::Finder(finder), MatchSource::Table),
        ..*inputs
    };
    let forced = ParseConfig {
        perturb: Some((effort.seed, 0.0)),
        ..*config
    };
    reparse_sourced(mb, env, &forced, &restricted)?;
    Ok(())
}

/// What one refinement does.
struct Step<'a> {
    tier: Tier,
    entropy: Effort,
    budget: &'a Budget,
}

/// Alternates parsing and entropy optimization until a round brings no
/// exact gain, the round budget is spent, or the time budget expires.
/// `bits` is the exact bits of `mb`; returns the exact bits of the best
/// round and of `mb` on return (the costs each step reports, which equal
/// [`exact_bits`], so it is not computed again).
fn refine(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    step: &Step<'_>,
    (config, inputs): (&ParseConfig, &SourcedInputs<'_>),
    mut bits: u64,
) -> Result<(u64, u64), Error> {
    let mut current = bits;
    for round in 0..step.tier.rounds {
        if round > 0 && step.budget.expired() {
            break;
        }
        let parsed = reparse_from(mb, env, config, inputs, current)?.bits_after;
        current = polish_from(mb, env, &step.entropy, parsed)?;
        if current >= bits {
            break;
        }
        bits = current;
    }
    Ok((bits, current))
}

/// Relative size of the symbol cost perturbation of a restart (5%, 15% and
/// 30% gave the same median gain on the dev sample).
const PERTURB_SCALE: f64 = 0.15;

/// Parser settings of the restarts of a tier: each starts from the
/// converged block, parses once under other symbol costs to leave the local
/// optimum (always taken, even if larger), and is refined again; the
/// smallest result is kept. The first restart of a tier with `kick` prices
/// symbols by the code lengths of an optimal prefix code of the converged
/// statistics (the integer costs the serializer really pays) instead of
/// their Shannon costs: on the effort 10 results of 11 dev files this kick
/// beat a 5% perturbation on 10 and one more plain round on all 11. The
/// other restarts perturb the costs (seeded by `Effort::seed`, the restart,
/// and the block position).
fn restarts(effort: &Effort, tier: &Tier, config: &ParseConfig, start: usize) -> Vec<ParseConfig> {
    let position = u64::try_from(start).unwrap_or(u64::MAX);
    (1..=tier.restarts)
        .map(|k| {
            let seed = effort.seed
                ^ position.rotate_left(17)
                ^ u64::from(k).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            if k == 1 && tier.kick {
                ParseConfig {
                    cost_mode: CostMode::CodeLengths,
                    perturb: Some((seed, 0.0)),
                    ..*config
                }
            } else {
                ParseConfig {
                    perturb: Some((seed, PERTURB_SCALE)),
                    ..*config
                }
            }
        })
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn reference(data: &[u8], quality: u8) -> Stream {
        let params = krapfli_cref::Params::new(quality, 16).unwrap();
        let bytes = krapfli_cref::compress(data, &params).unwrap();
        krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
    }

    #[test]
    fn structure_stage_errors_propagate() {
        let data: Vec<u8> = b"the meta-block of the window and the time, "
            .iter()
            .copied()
            .cycle()
            .take(3000)
            .collect();
        let good = reference(&data, 11);
        let worse = reference(&data, 0);
        assert!(bytes(&worse).unwrap() > bytes(&good).unwrap());
        // No improvement is a normal outcome: the better stream is kept.
        let kept = keep_restructured(good.clone(), Ok(worse.clone())).unwrap();
        assert_eq!(kept, good);
        let taken = keep_restructured(worse, Ok(good.clone())).unwrap();
        assert_eq!(taken, good);
        // A failure of the stage is reported, not swallowed.
        let failed = keep_restructured(good, Err(Error::InvariantViolated("test")));
        assert_eq!(failed, Err(Error::InvariantViolated("test")));
    }

    #[test]
    fn restarts_are_seeded_per_effort_and_block() {
        let effort = |level, seed| Effort { level, seed };
        let config = ParseConfig::from_effort(&effort(1, 0));
        let run = |e: Effort, start| restarts(&e, &tier::of(e.level), &config, start);
        assert_eq!(run(effort(1, 0), 0).len(), 0);
        assert_eq!(run(effort(5, 0), 0).len(), 1);
        let a = run(effort(100, 5), 0);
        let b = run(effort(100, 5), 0);
        let c = run(effort(100, 6), 0);
        let d = run(effort(100, 5), 1 << 16);
        assert_eq!(a.len(), 2);
        let seeds =
            |v: &[ParseConfig]| v.iter().map(|c| c.perturb.map(|p| p.0)).collect::<Vec<_>>();
        assert_eq!(seeds(&a), seeds(&b));
        assert_ne!(seeds(&a), seeds(&c));
        assert_ne!(seeds(&a), seeds(&d));
    }

    #[test]
    fn first_restart_is_a_code_length_kick() {
        let effort = |level| Effort { level, seed: 3 };
        let config = ParseConfig::from_effort(&effort(10));
        let run = |e: Effort| restarts(&e, &tier::of(e.level), &config, 0);
        for level in [5, 100, 1000] {
            let r = run(effort(level));
            let first = r.first().unwrap();
            assert_eq!(first.cost_mode, CostMode::CodeLengths);
            // Taken even if larger, but with unperturbed costs.
            assert_eq!(first.perturb.map(|p| p.1), Some(0.0));
            for later in r.iter().skip(1) {
                assert_eq!(later.cost_mode, config.cost_mode);
                assert_eq!(later.perturb.map(|p| p.1), Some(PERTURB_SCALE));
            }
        }
        assert_eq!(run(effort(1)), Vec::<ParseConfig>::new());
        // Effort 10 restarts by perturbation only (the kick starts at 11).
        let ten = run(effort(10));
        assert_eq!(ten.len(), 1);
        assert!(ten.iter().all(|c| c.cost_mode == config.cost_mode));
    }

    #[test]
    fn basin_parse_drops_short_matches_and_decodes() {
        let data: Vec<u8> = b"abcab the window, the time, the meta-block of time. "
            .iter()
            .copied()
            .cycle()
            .take(4000)
            .collect();
        let stream = reference(&data, 11);
        let mb = stream
            .meta_blocks
            .iter()
            .find_map(|b| match b {
                MetaBlock::Compressed(mb) => Some(mb),
                MetaBlock::Uncompressed(_) => None,
            })
            .unwrap();
        let env = MetaBlockEnv {
            data: &data,
            start: 0,
            window_bits: stream.window_bits,
        };
        let effort = Effort { level: 10, seed: 0 };
        let len = meta_block_len(mb, &env).unwrap();
        let table = build_match_table(&env, len, match_config(&effort)).unwrap();
        let start_cache = krapfli::distance::DistanceCache::default().0;
        let inputs = SourcedInputs {
            start_cache,
            matches: MatchSource::Table(&table),
            dict: None,
        };
        let config = ParseConfig::from_effort(&effort);
        for min_len in [4, 8, 64] {
            let mut cand = (**mb).clone();
            basin_parse(&mut cand, &env, (&effort, min_len), (&config, &inputs), len).unwrap();
            assert!(end_cache(&cand, &env, start_cache).is_ok());
            // Every explicit backward match is at least `min_len` long (short
            // codes may still repeat a distance; dictionary references, whose
            // distances lie beyond the data, stay).
            let explicit = cand.commands.iter().filter(|c| {
                c.copy_len > 0
                    && c.dist_symbol == krapfli::ir::DistSymbol::Explicit
                    && usize::try_from(c.distance).unwrap() <= data.len()
            });
            assert!(explicit.clone().all(|c| c.copy_len >= min_len));
        }
    }
}

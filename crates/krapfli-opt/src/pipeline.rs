//! The top-level optimization pipeline.
//!
//! Every compressed meta-block is optimized in stream order by alternating the
//! optimal parser ([`crate::parse`]) and the entropy-stage optimizer
//! ([`crate::entropy`]) until a round brings no exact gain or the round budget
//! derived from the effort level is spent.

use crate::dict::DictIndex;
use crate::entropy::{exact_bits, optimize_entropy};
use crate::parse::{
    DictMatcher, ParseConfig, ParseInputs, build_match_table, end_cache, meta_block_len,
    rebase_start_cache, reparse_with,
};
use crate::types::{Effort, Error};
use krapfli::ir::{CompressedMetaBlock, MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv};
use krapfli_lz::Config;

/// Effort level from which the match finder runs in exact mode.
const EXACT_MATCH_EFFORT: u32 = 100;

/// Optimizes every meta-block of `stream`, which must decode to `data`.
///
/// The result decodes to the same bytes. Each meta-block's exact serialized
/// cost is never larger than on entry. The output is a pure function of the
/// arguments.
///
/// # Errors
///
/// Returns an error if the stream is invalid, does not decode to `data`, or an
/// optimizer fails.
pub fn optimize_stream(stream: &Stream, data: &[u8], effort: &Effort) -> Result<Stream, Error> {
    if effort.level == 0 || data.is_empty() {
        return Ok(stream.clone());
    }
    let (decoded, traces) = krapfli::interpret::execute(stream, &Limits::unlimited())?;
    if decoded != data {
        return Err(Error::InvariantViolated(
            "stream does not decode to the data",
        ));
    }
    let dict = DictIndex::shared()?;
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
        cache = optimize_block(mb, &env, effort, (cache, dict))?;
    }
    Ok(out)
}

/// Number of parse and entropy rounds for an effort level.
fn rounds_for(effort: &Effort) -> u32 {
    match effort.level {
        0..=1 => 1,
        2..=10 => 2,
        11..=100 => 4,
        _ => 8,
    }
}

/// Match finder configuration for an effort level.
fn match_config(effort: &Effort) -> Config {
    if effort.level >= EXACT_MATCH_EFFORT {
        Config::exact()
    } else {
        Config::practical()
    }
}

/// Optimizes one meta-block and returns the distance cache at its end.
fn optimize_block(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
    (start_cache, dict): ([u32; 4], &dyn DictMatcher),
) -> Result<[u32; 4], Error> {
    rebase_start_cache(mb, env, start_cache)?;
    let len = meta_block_len(mb, env)?;
    let table = build_match_table(env, len, match_config(effort))?;
    let inputs = ParseInputs {
        start_cache,
        matches: &table,
        dict: Some(dict),
    };
    let config = ParseConfig::from_effort(effort);
    let mut bits = exact_bits(mb, env)?;
    for _ in 0..rounds_for(effort) {
        reparse_with(mb, env, &config, &inputs)?;
        optimize_entropy(mb, env, effort)?;
        let now = exact_bits(mb, env)?;
        if now >= bits {
            break;
        }
        bits = now;
    }
    end_cache(mb, env, start_cache)
}

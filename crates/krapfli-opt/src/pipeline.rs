//! The top-level optimization pipeline.
//!
//! Every compressed meta-block is optimized in stream order by alternating the
//! optimal parser ([`crate::parse`]) and the entropy-stage optimizer
//! ([`crate::entropy`]) until a round brings no exact gain or the round budget
//! derived from the effort level is spent. At levels above 1 the level-1
//! pipeline also runs, and when it wins the higher level is re-run from its
//! result (the entropy optimizer is not monotone in effort: on 1 MiB of
//! consecutive u32 values, its level-10 command block split search misses a
//! split that level 1 finds, ending about 5 times larger). The meta-block
//! structure stage ([`crate::meta`]) runs last.

use crate::dict::DictIndex;
use crate::entropy::{exact_bits, optimize_entropy};
use crate::meta::Stages;
use crate::parse::{
    DictMatcher, MatchSource, ParseConfig, SourcedInputs, build_match_table, end_cache,
    meta_block_len, rebase_start_cache, reparse_sourced,
};
use crate::types::{Effort, Error};
use krapfli::ir::{CompressedMetaBlock, MetaBlock, Stream};
use krapfli::{Limits, MetaBlockEnv, SerializeOptions, stream_bits};
use krapfli_lz::Config;

/// Effort level from which the match finder runs in exact mode.
const EXACT_MATCH_EFFORT: u32 = 100;

/// Largest meta-block (in bytes) whose match table is built once and kept for
/// all its parses (about 50 bytes per byte). Larger meta-blocks run the match
/// finder again for every parse through a sliding window, which keeps memory
/// bounded by the parse segment size.
const TABLE_LIMIT: usize = 1 << 20;

/// Optimizes every meta-block of `stream`, which must decode to `data`, then
/// its meta-block structure (see [`crate::meta`]).
///
/// The result decodes to the same bytes and is never larger than the
/// per-block pipeline alone, nor (at levels above 1) than the level-1
/// result. The output is a pure function of the arguments.
///
/// # Errors
///
/// Returns an error if the stream is invalid, does not decode to `data`, or an
/// optimizer fails.
pub fn optimize_stream(stream: &Stream, data: &[u8], effort: &Effort) -> Result<Stream, Error> {
    optimize_stream_with(stream, data, effort, Stages::default())
}

/// [`optimize_stream`] running only the given `stages`.
pub(crate) fn optimize_stream_with(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    stages: Stages,
) -> Result<Stream, Error> {
    if effort.level == 0 || data.is_empty() {
        return Ok(stream.clone());
    }
    if krapfli::interpret(stream, &Limits::unlimited())? != data {
        return Err(Error::InvariantViolated(
            "stream does not decode to the data",
        ));
    }
    let dict = DictIndex::shared()?;
    let mut best = optimize_blocks(stream, data, effort, dict)?;
    if stages.level_one_guard && effort.level > 1 {
        let one = Effort {
            level: 1,
            seed: effort.seed,
        };
        let low = optimize_blocks(stream, data, &one, dict)?;
        if bytes(&low)? < bytes(&best)? {
            let chained = optimize_blocks(&low, data, effort, dict)?;
            best = smaller(low, chained)?;
        }
    }
    if stages.structure {
        let restructured = crate::meta::restructure(&best, data, effort, dict);
        best = keep_restructured(best, restructured)?;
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
    Ok(bits.div_ceil(8))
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
fn optimize_blocks(
    stream: &Stream,
    data: &[u8],
    effort: &Effort,
    dict: &dyn DictMatcher,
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
pub(crate) fn optimize_block(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
    (start_cache, dict): ([u32; 4], &dyn DictMatcher),
) -> Result<[u32; 4], Error> {
    rebase_start_cache(mb, env, start_cache)?;
    let len = meta_block_len(mb, env)?;
    let table = if len <= TABLE_LIMIT {
        Some(build_match_table(env, len, match_config(effort))?)
    } else {
        None
    };
    let inputs = SourcedInputs {
        start_cache,
        matches: table.as_ref().map_or(
            MatchSource::Finder(match_config(effort)),
            MatchSource::Table,
        ),
        dict: Some(dict),
    };
    let config = ParseConfig::from_effort(effort);
    let mut bits = refine(mb, env, effort, (&config, &inputs))?;
    for variant in restarts(effort, &config, env.start) {
        let mut cand = mb.clone();
        reparse_sourced(&mut cand, env, &variant, &inputs)?;
        optimize_entropy(&mut cand, env, &entropy_effort(effort))?;
        let now = refine(&mut cand, env, effort, (&config, &inputs))?;
        if now < bits {
            *mb = cand;
            bits = now;
        }
    }
    end_cache(mb, env, start_cache)
}

/// Alternates parsing and entropy optimization until a round brings no
/// exact gain or the round budget is spent; returns the exact bits.
fn refine(
    mb: &mut CompressedMetaBlock,
    env: &MetaBlockEnv<'_>,
    effort: &Effort,
    (config, inputs): (&ParseConfig, &SourcedInputs<'_>),
) -> Result<u64, Error> {
    let mut bits = exact_bits(mb, env)?;
    for _ in 0..rounds_for(effort) {
        reparse_sourced(mb, env, config, inputs)?;
        optimize_entropy(mb, env, &entropy_effort(effort))?;
        let now = exact_bits(mb, env)?;
        if now >= bits {
            break;
        }
        bits = now;
    }
    Ok(bits)
}

/// The effort of the entropy stage inside the per-block loop.
fn entropy_effort(effort: &Effort) -> Effort {
    Effort {
        level: effort.level,
        seed: effort.seed,
    }
}

/// Relative size of the symbol cost perturbation of a restart (5%, 15% and
/// 30% gave the same median gain on the dev sample).
const PERTURB_SCALE: f64 = 0.15;

/// Parser settings of the restarts at an effort level: each starts from the
/// converged block, parses once under perturbed symbol costs (seeded by
/// `Effort::seed`, the restart, and the block position) to leave the local
/// optimum, and is refined again; the smallest result is kept.
fn restarts(effort: &Effort, config: &ParseConfig, start: usize) -> Vec<ParseConfig> {
    let count: u32 = match effort.level {
        0..=10 => 0,
        11..=100 => 2,
        _ => 4,
    };
    let position = u64::try_from(start).unwrap_or(u64::MAX);
    (1..=count)
        .map(|k| {
            let seed = effort.seed
                ^ position.rotate_left(17)
                ^ u64::from(k).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            ParseConfig {
                perturb: Some((seed, PERTURB_SCALE)),
                ..*config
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
        assert_eq!(restarts(&effort(1, 0), &config, 0).len(), 0);
        let a = restarts(&effort(100, 5), &config, 0);
        let b = restarts(&effort(100, 5), &config, 0);
        let c = restarts(&effort(100, 6), &config, 0);
        let d = restarts(&effort(100, 5), &config, 1 << 16);
        assert_eq!(a.len(), 2);
        let seeds =
            |v: &[ParseConfig]| v.iter().map(|c| c.perturb.map(|p| p.0)).collect::<Vec<_>>();
        assert_eq!(seeds(&a), seeds(&b));
        assert_ne!(seeds(&a), seeds(&c));
        assert_ne!(seeds(&a), seeds(&d));
    }
}

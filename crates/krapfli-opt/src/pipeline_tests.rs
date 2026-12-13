// SPDX-License-Identifier: MIT
//! Tests of the per-block pipeline.
#![allow(clippy::unwrap_used)]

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
    let seeds = |v: &[ParseConfig]| v.iter().map(|c| c.perturb.map(|p| p.0)).collect::<Vec<_>>();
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
        let basin = Basin {
            min_len,
            len,
            table: true,
        };
        basin_parse(&mut cand, &env, (&effort, &basin), (&config, &inputs)).unwrap();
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

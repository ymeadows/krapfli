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

#[test]
fn several_parses_counts_every_source_of_a_second_parse() {
    let config = ParseConfig {
        iterations: 1,
        ..ParseConfig::from_effort(&Effort { level: 1, seed: 0 })
    };
    let once = Tier {
        rounds: 1,
        restarts: 0,
        basins: &[],
        ..tier::of(1)
    };
    assert!(!several_parses(&once, &config));
    // Each source alone, at the smallest count that parses twice.
    assert!(several_parses(&Tier { rounds: 2, ..once }, &config));
    assert!(several_parses(
        &Tier {
            restarts: 1,
            ..once
        },
        &config
    ));
    assert!(several_parses(
        &Tier {
            basins: &[8],
            ..once
        },
        &config
    ));
    let twice = ParseConfig {
        iterations: 2,
        ..config
    };
    assert!(several_parses(&once, &twice));
    // A tier without rounds parses no more than once.
    assert!(!several_parses(&Tier { rounds: 0, ..once }, &config));
}

#[test]
fn match_finder_is_exact_from_effort_100() {
    let config = |level| match_config(&Effort { level, seed: 0 });
    assert_eq!(config(1), Config::practical());
    assert_eq!(config(99), Config::practical());
    assert_eq!(config(100), Config::exact());
    assert_eq!(config(1000), Config::exact());
}

#[test]
fn restart_seeds_mix_seed_position_and_index() {
    let effort = Effort {
        level: 1000,
        seed: 0x0123_4567_89ab_cdef,
    };
    let config = ParseConfig::from_effort(&effort);
    let start = 0x0003_0005_usize;
    let seeds: Vec<u64> = restarts(&effort, &tier::of(effort.level), &config, start)
        .iter()
        .map(|c| c.perturb.unwrap().0)
        .collect();
    let position = 0x0003_0005_u64.rotate_left(17);
    let expected: Vec<u64> = (1..=4u64)
        .map(|k| effort.seed ^ position ^ k.wrapping_mul(0x9e37_79b9_7f4a_7c15))
        .collect();
    assert_eq!(seeds, expected);
}

#[test]
fn level_zero_returns_the_input() {
    let data = crate::golden_tests::sample(7, 3000);
    let stream = reference(&data, 1);
    let options = Options {
        single_tier: true,
        ..Options::default()
    };
    let zero =
        optimize_stream_with_options(&stream, &data, &Effort { level: 0, seed: 0 }, &options)
            .unwrap();
    assert_eq!(zero.stream, stream);
    let one = optimize_stream_with_options(&stream, &data, &Effort { level: 1, seed: 0 }, &options)
        .unwrap();
    assert!(bytes(&one.stream).unwrap() < bytes(&stream).unwrap());
}

fn reference_window(data: &[u8], lgwin: u8) -> Stream {
    let params = krapfli_cref::Params::new(1, lgwin).unwrap();
    let bytes = krapfli_cref::compress(data, &params).unwrap();
    krapfli::parse(&bytes, &Limits::unlimited()).unwrap()
}

#[test]
fn only_inputs_that_fit_a_16_bit_window_get_its_header() {
    let lines = |n: usize| -> Vec<u8> {
        (0..n)
            .flat_map(|i| format!("line {:07}\n", i * 7 % 10_000_000).into_bytes())
            .collect()
    };
    let effort = Effort { level: 1, seed: 0 };
    // Without the structure stage (level 1), a small input gets the 16-bit
    // window header...
    let small = lines(420);
    assert!(small.len() > 4096);
    let stream = reference_window(&small, 17);
    assert_eq!(
        optimize_stream(&stream, &small, &effort)
            .unwrap()
            .window_bits,
        16
    );
    // ...and a larger one does not, even when all its distances are short
    // and the header would save a byte.
    let large = lines(5109);
    assert!(large.len() > SMALL_WINDOW_INPUT + 16);
    let stream = reference_window(&large, 17);
    let out = optimize_stream(&stream, &large, &effort).unwrap();
    assert_eq!(out.window_bits, 18);
    let lowered = crate::meta::lower_window(&out, &large).unwrap();
    assert!(bytes(&lowered).unwrap() < bytes(&out).unwrap());
    // One byte over the bound, too.
    let mut just_over = lines(5100);
    just_over.truncate(SMALL_WINDOW_INPUT.saturating_add(1));
    let just_over = just_over.as_slice();
    let stream = reference_window(just_over, 17);
    let out = optimize_stream(&stream, just_over, &effort).unwrap();
    assert_eq!(out.window_bits, 18);
    let lowered = crate::meta::lower_window(&out, just_over).unwrap();
    assert!(bytes(&lowered).unwrap() < bytes(&out).unwrap());
}

#[test]
fn the_block_plan_caps_the_label_memory() {
    let effort = Effort { level: 10, seed: 0 };
    let plan = |label_memory| BlockPlan {
        table: None,
        label_memory,
    };
    let config = parse_config(&effort, &tier::of(10), &plan(1000));
    assert_eq!(config.label_memory, 1000);
    let free = parse_config(&effort, &tier::of(10), &plan(usize::MAX));
    assert_eq!(
        free.label_memory,
        ParseConfig::from_effort(&effort).label_memory
    );
}

/// The first meta-block of a quality 5 stream of a sample, with a match
/// table, refined at level 1 settings with `rounds` rounds under `budget`:
/// the exact bits of the best round and of the result, and the result.
fn refined(rounds: u32, budget: &Budget) -> (u64, u64, CompressedMetaBlock) {
    let data = crate::golden_tests::sample(8, 6000);
    let stream = reference(&data, 5);
    let mut mb = stream
        .meta_blocks
        .iter()
        .find_map(|b| match b {
            MetaBlock::Compressed(mb) => Some((**mb).clone()),
            MetaBlock::Uncompressed(_) => None,
        })
        .unwrap();
    let env = MetaBlockEnv {
        data: &data,
        start: 0,
        window_bits: stream.window_bits,
    };
    let effort = Effort { level: 1, seed: 0 };
    let len = meta_block_len(&mb, &env).unwrap();
    let table = build_match_table(&env, len, match_config(&effort)).unwrap();
    let inputs = SourcedInputs {
        start_cache: krapfli::distance::DistanceCache::default().0,
        matches: MatchSource::Table(&table),
        dict: None,
    };
    let config = ParseConfig::from_effort(&effort);
    let step = Step {
        tier: Tier {
            rounds,
            ..tier::of(1)
        },
        entropy: effort,
        budget,
    };
    let bits = exact_bits(&mb, &env).unwrap();
    let (best, current) = refine(&mut mb, &env, &step, (&config, &inputs), bits).unwrap();
    assert!(best < bits, "the first round gains");
    (best, current, mb)
}

#[test]
fn refinement_rounds_continue_while_they_gain() {
    let free = Budget::unlimited();
    let (one, _, _) = refined(1, &free);
    let (three, current, _) = refined(3, &free);
    assert!(three < one, "{three} {one}");
    assert!(current >= three);
}

#[test]
fn an_expired_budget_still_runs_the_first_round() {
    let flag = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let stopped = Budget::new(&Options {
        cancel: Some(flag),
        ..Options::default()
    });
    assert!(stopped.expired());
    let free = Budget::unlimited();
    let (one, _, one_mb) = refined(1, &free);
    let (late, _, late_mb) = refined(3, &stopped);
    assert_eq!((late, late_mb), (one, one_mb));
}

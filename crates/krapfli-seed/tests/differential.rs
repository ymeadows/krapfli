// SPDX-License-Identifier: MIT
//! Byte identity of krapfli-seed with the C reference encoder (google/brotli
//! v1.2.1 through `krapfli-cref`) for every seed configuration krapfli uses.
#![allow(missing_docs, reason = "test crate")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "integration test helpers fail the test by panicking"
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use common::{Config, all_configs, compare, conformance_files, generated_inputs, run_parallel};
use proptest::prelude::*;

fn report(what: &str, cases: usize, failures: &[String]) {
    println!("{what}: {cases} cases, {} mismatches", failures.len());
    assert!(
        failures.is_empty(),
        "{what}: {} of {cases} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Every configuration on every generated input (empty, one byte, runs,
/// random, repetitive, text, and inputs that cross the 64 KiB block size).
#[test]
fn generated_inputs_match_at_every_configuration() {
    let inputs = generated_inputs();
    let jobs: Vec<(usize, Config)> = (0..inputs.len())
        .flat_map(|i| all_configs().into_iter().map(move |c| (i, c)))
        .collect();
    let failures = run_parallel(&jobs, common::threads(), |(i, config)| {
        let (name, data) = &inputs[*i];
        compare(data, *config)
            .map(drop)
            .map_err(|e| format!("{name}: {e}"))
    });
    report("generated inputs", jobs.len(), &failures);
}

/// The conformance files at the seeds of efforts 1 to 10.
#[test]
fn conformance_files_match_at_default_configurations() {
    let files = conformance_files();
    let jobs: Vec<(std::path::PathBuf, Config)> = files
        .iter()
        .flat_map(|f| {
            let len = std::fs::metadata(f).unwrap().len() as usize;
            common::default_configs(len)
                .into_iter()
                .map(move |c| (f.clone(), c))
        })
        .collect();
    let failures = run_parallel(&jobs, common::threads(), |(path, config)| {
        let data = std::fs::read(path).unwrap();
        compare(&data, *config)
            .map(drop)
            .map_err(|e| format!("{}: {e}", path.display()))
    });
    report("conformance, default seeds", jobs.len(), &failures);
}

/// The conformance files up to 64 KiB at the extra seeds of efforts 11 and
/// up (every window from 16, every mode, the block sizes).
#[test]
fn small_conformance_files_match_at_extended_configurations() {
    let files: Vec<_> = conformance_files()
        .into_iter()
        .filter(|f| std::fs::metadata(f).unwrap().len() <= 64 * 1024)
        .collect();
    let jobs: Vec<(std::path::PathBuf, Config)> = files
        .iter()
        .flat_map(|f| {
            let len = std::fs::metadata(f).unwrap().len() as usize;
            common::extended_configs(len)
                .into_iter()
                .map(move |c| (f.clone(), c))
        })
        .collect();
    let failures = run_parallel(&jobs, common::threads(), |(path, config)| {
        let data = std::fs::read(path).unwrap();
        compare(&data, *config)
            .map(drop)
            .map_err(|e| format!("{}: {e}", path.display()))
    });
    report("conformance, extended seeds", jobs.len(), &failures);
}

/// An input above the 512 KiB chunk both encoders are fed in, so the
/// encoders see the same `Process` call boundaries.
#[test]
fn chunked_input_matches() {
    let mut data = common::text_like(600_000, 5);
    data.extend(common::random_bytes(100_000, 6));
    data.extend(common::text_like(400_000, 5));
    let configs = [
        Config::q11(24),
        Config {
            quality: 10,
            ..Config::q11(20)
        },
        Config {
            lgblock: 16,
            mode: krapfli_seed::Mode::Text,
            ..Config::q11(18)
        },
    ];
    let failures = run_parallel(&configs, common::threads(), |config| {
        compare(&data, *config).map(drop)
    });
    report("chunked input", configs.len(), &failures);
}

/// Inputs that end exactly on an input block boundary. The C encoder encodes
/// a block as soon as a Process call fills it, unless output from an earlier
/// block of the same call is still waiting; this decides whether the final
/// meta-block is written as last or followed by an empty last meta-block.
#[test]
fn block_aligned_inputs_match() {
    let cases: Vec<(Vec<u8>, Config)> = vec![
        // One full 64 KiB block of literals (flushed as not last).
        (skewed(1 << 16, 21), Config::q11(16)),
        (
            skewed(1 << 16, 22),
            Config {
                quality: 10,
                ..Config::q11(16)
            },
        ),
        // Two full blocks: the second is held for Finish.
        (counter_u32(1 << 15), Config::q11(12)),
        (skewed(1 << 17, 23), Config::q11(16)),
        // A full 256 KiB block (lgwin 19 uses 2^18 byte blocks).
        (skewed(1 << 18, 24), Config::q11(19)),
        (
            skewed(1 << 18, 25),
            Config {
                hint: true,
                ..Config::q11(19)
            },
        ),
    ];
    let failures = run_parallel(&cases, common::threads(), |(data, config)| {
        compare(data, *config).map(drop)
    });
    report("block-aligned inputs", cases.len(), &failures);
}

/// Random bytes from a 16-symbol alphabet: compressible, but all literals.
/// (Fully random data is stored uncompressed, and an uncompressed meta-block
/// is never the last one, so it would not exercise the difference.)
fn skewed(len: usize, seed: u64) -> Vec<u8> {
    common::random_bytes(len, seed)
        .into_iter()
        .map(|b| b'a' + (b & 15))
        .collect()
}

/// Little-endian u32 counter, like the corpus file `synthetic/counter-u32-1m`.
fn counter_u32(count: u32) -> Vec<u8> {
    (0..count).flat_map(u32::to_le_bytes).collect()
}

/// A literal block split whose final assignment hinges on a near tie in the
/// cost estimates. An oracle built with fused multiply-add contraction (the
/// default for clang and GCC on arm64) rounds those costs differently and
/// picks another block type here; `krapfli-cref` is built with
/// `-ffp-contract=off`, which matches strict IEEE arithmetic and x86-64.
#[test]
fn near_tie_block_split_matches() {
    let data: Vec<u8> = counter_u32(75_000);
    compare(&data, Config::q11(22)).unwrap();
}

fn config_strategy() -> impl Strategy<Value = Config> {
    (
        10u8..=11,
        10u8..=24,
        0usize..3,
        0usize..common::LGBLOCKS.len(),
        any::<bool>(),
    )
        .prop_map(|(quality, lgwin, mode, lgblock, hint)| Config {
            quality,
            lgwin,
            mode: common::MODES[mode],
            lgblock: common::LGBLOCKS[lgblock],
            hint,
        })
}

fn input_strategy() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        proptest::collection::vec(any::<u8>(), 0..4096),
        proptest::collection::vec(0u8..4, 0..20_000),
        (proptest::collection::vec(any::<u8>(), 1..64), 1usize..400)
            .prop_map(|(unit, n)| unit.repeat(n)),
        (0usize..30_000, any::<u64>()).prop_map(|(len, seed)| common::text_like(len, seed | 1)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    #[test]
    fn arbitrary_inputs_match(data in input_strategy(), config in config_strategy()) {
        let result = compare(&data, config);
        prop_assert!(result.is_ok(), "{}", result.unwrap_err());
    }
}

/// Small crafted inputs that sit on encoder thresholds, each pinned against
/// the C encoder.
#[test]
fn threshold_inputs_match() {
    let cases: Vec<(&str, Vec<u8>, Config)> = vec![
        // Six equal bytes compress to exactly 4 bytes more than the input:
        // the compressed meta-block is kept, not stored.
        ("run of 6", vec![b'a'; 6], Config::q11(22)),
        (
            "run of 6, q10",
            vec![b'a'; 6],
            Config {
                quality: 10,
                ..Config::q11(22)
            },
        ),
        // A final block of 4 bytes whose only match lies 124 bytes back,
        // across the block boundary: it is found only through the positions
        // stitched to the previous block.
        (
            "stitched tail",
            stitched_tail(),
            Config {
                lgblock: 16,
                ..Config::q11(22)
            },
        ),
        // A literal split whose block assignment changes at the end of the
        // 2000-symbol prologue of the switch cost.
        (
            "mapsdatazrh",
            std::fs::read(
                common::workspace_root().join("tests/conformance/google-brotli/mapsdatazrh"),
            )
            .unwrap(),
            Config {
                quality: 10,
                mode: krapfli_seed::Mode::Text,
                lgblock: 18,
                ..Config::q11(24)
            },
        ),
    ];
    let failures = run_parallel(&cases, common::threads(), |(name, data, config)| {
        compare(data, *config)
            .map(drop)
            .map_err(|e| format!("{name}: {e}"))
    });
    report("threshold inputs", cases.len(), &failures);
}

/// One 64 KiB block of 6-bit noise, then 4 bytes copied from 124 bytes back.
fn stitched_tail() -> Vec<u8> {
    let mut data: Vec<u8> = common::random_bytes(1 << 16, 129)
        .into_iter()
        .map(|b| b % 64)
        .collect();
    let from = data.len() - 124;
    data.extend_from_within(from..from + 4);
    data
}

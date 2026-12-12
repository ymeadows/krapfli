//! Serializer tests: plan consistency checks and exact costs at every effort.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use super::*;
use crate::context::ContextMode;
use crate::distance::DistanceParams;
use crate::encode::code_table::CodeTable;
use crate::ir::{BlockSplit, Command, DistSymbol, PrefixCode};

/// One insert-only command over two literal block types and two trees.
fn two_tree_block(data: &[u8]) -> CompressedMetaBlock {
    let n = data.len() as u32;
    let mut map = vec![0u8; 64];
    map.extend(core::iter::repeat_n(1u8, 64));
    CompressedMetaBlock {
        commands: vec![Command {
            insert_len: n,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        }],
        literals: data.to_vec(),
        distance_params: DistanceParams::default(),
        literal_split: BlockSplit {
            num_types: 2,
            types: vec![0, 1, 0],
            lengths: vec![7, n - 17, 10],
        },
        command_split: BlockSplit::single(1),
        distance_split: BlockSplit::single(0),
        context_modes: vec![ContextMode::Lsb6, ContextMode::Utf8],
        literal_context_map: map,
        distance_context_map: vec![0; 4],
        codes: None,
    }
}

fn sample() -> Vec<u8> {
    (0..300u32)
        .map(|i| b"abcdefghij0123"[(i * 7 % 14) as usize])
        .collect()
}

#[test]
fn inconsistent_plans_are_errors() {
    let data = sample();
    let mb = two_tree_block(&data);
    let env = MetaBlockEnv {
        data: &data,
        start: 0,
        window_bits: 16,
    };
    let plan = plan_built(&mb, &env, CodeEffort::Fast).unwrap();
    assert!(plan_cost(&mb, &env, &plan).is_ok());
    let write = |p: &Plan| write_compressed(&mut BitCounter::new(0), &mb, &env, p, true);
    let mut missing_tree = plan.clone();
    missing_tree.literal.pop();
    assert!(matches!(write(&missing_tree), Err(Error::InvalidIr(_))));
    let mut missing_switch = plan.clone();
    missing_switch.switches[0] = None;
    assert!(matches!(write(&missing_switch), Err(Error::InvalidIr(_))));
    let mut short_switches = plan.clone();
    if let Some(side) = short_switches.switches[0].as_mut() {
        side.plan.switches.clear();
    }
    assert!(matches!(write(&short_switches), Err(Error::InvalidIr(_))));
    let mut wrong_code = plan.clone();
    wrong_code.literal[0] = CodeTable::new(PrefixCode::Single(b'z'.into()), 256);
    assert!(matches!(write(&wrong_code), Err(Error::InvalidIr(_))));
    let mut no_commands = plan;
    no_commands.command.clear();
    assert!(matches!(write(&no_commands), Err(Error::InvalidIr(_))));
}

#[test]
fn every_effort_is_exact_and_never_larger() {
    let data = sample();
    let mb = two_tree_block(&data);
    let stream = Stream {
        window_bits: 16,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb.clone()))],
    };
    let env = MetaBlockEnv {
        data: &data,
        start: 0,
        window_bits: 16,
    };
    let fast = SerializeOptions::default();
    let base = serialize_with(&stream, &fast).unwrap().len();
    for effort in [CodeEffort::Exact, CodeEffort::Search] {
        let opts = SerializeOptions {
            code_effort: effort,
            allow_uncompressed: false,
            ..SerializeOptions::strongest()
        };
        let (bytes, reports) = serialize_report(&stream, &opts).unwrap();
        assert!(bytes.len() <= base);
        let cost = meta_block_cost(&mb, &env, &opts).unwrap();
        assert_eq!(cost.total(), reports[0].bits);
        assert_eq!(stream_bits(&stream, &opts).unwrap(), bytes.len() as u64 * 8);
        let back = crate::decode(&bytes, &Limits::default()).unwrap();
        assert_eq!(back, data);
    }
}

#[test]
fn uncompressed_sizes() {
    assert_eq!(uncompressed_bits(0, 1), 20 + 4 + 8);
    assert_eq!(uncompressed_bits(4, 1), 20 + 8);
    assert_eq!(uncompressed_bits(0, 1 << 24), 28 + 4 + (8 << 24));
}

#[test]
fn empty_stream() {
    let s = Stream {
        window_bits: 16,
        meta_blocks: vec![],
    };
    assert_eq!(serialize(&s).unwrap(), vec![0x06]);
    assert_eq!(stream_bits(&s, &SerializeOptions::default()).unwrap(), 8);
    let cost = CostBreakdown {
        header: 1,
        literals: 2,
        ..CostBreakdown::default()
    };
    assert_eq!(cost.total(), 3);
}

// SPDX-License-Identifier: MIT
//! Regression tests for bugs found by adversarial review and fuzzing.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

mod common;

use krapfli::bit_writer::{BitSink, BitWriter};
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::{Error, Limits, MetaBlockEnv, SerializeOptions};

const TOO_LONG: Error = Error::InvalidIr("meta-block longer than 2^24 bytes");

fn compressed(commands: Vec<Command>, literals: Vec<u8>) -> CompressedMetaBlock {
    let dist = commands
        .iter()
        .filter(|c| c.copy_len != 0 && c.dist_symbol != DistSymbol::Implicit)
        .count() as u32;
    CompressedMetaBlock {
        literal_split: BlockSplit::single(literals.len() as u32),
        command_split: BlockSplit::single(commands.len() as u32),
        distance_split: BlockSplit::single(dist),
        commands,
        literals,
        distance_params: DistanceParams::new(0, 0).unwrap(),
        context_modes: vec![ContextMode::Lsb6],
        literal_context_map: vec![0; 64],
        distance_context_map: vec![0; 4],
        codes: None,
    }
}

fn explicit(insert_len: u32, copy_len: u32, distance: u32) -> Command {
    Command {
        insert_len,
        copy_len,
        distance,
        dist_symbol: DistSymbol::Explicit,
    }
}

/// A meta-block whose copies add up to far more than 2^24 bytes used to be
/// executed in full before its length was checked, so `serialize` (which
/// runs without limits) allocated about 16 MiB per command of a hostile IR.
/// The length is now checked before each write.
#[test]
fn oversized_meta_block_is_rejected_before_it_is_materialized() {
    let commands = vec![explicit(0, 16_779_333, 1); 64];
    let mut commands_with_seed = vec![explicit(1, 16_779_333, 1)];
    commands_with_seed.extend(commands);
    let mb = compressed(commands_with_seed, vec![b'a']);
    let stream = Stream {
        window_bits: 16,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb.clone()))],
    };
    // With a 32 MiB output limit the old code reported OutputLimit, i.e. it
    // had produced more than 2^24 bytes of this meta-block.
    let limits = Limits {
        max_output_bytes: 1 << 25,
        max_memory_bytes: usize::MAX,
    };
    assert_eq!(krapfli::interpret(&stream, &limits), Err(TOO_LONG));
    // Without the fix this would try to produce about 1 GiB.
    assert_eq!(krapfli::serialize(&stream), Err(TOO_LONG));
    assert_eq!(
        krapfli::stream_bits(&stream, &SerializeOptions::default()),
        Err(TOO_LONG)
    );
    // The cost function must not report a cost for an unwritable meta-block.
    let data = b"a";
    let env = MetaBlockEnv {
        data,
        start: 0,
        window_bits: 16,
    };
    assert_eq!(
        krapfli::meta_block_cost(&mb, &env, &SerializeOptions::default()),
        Err(TOO_LONG)
    );
}

/// A meta-block of exactly 2^24 bytes built from copies is still accepted.
#[test]
fn meta_block_of_exactly_2_pow_24_bytes_from_copies() {
    let mb = compressed(vec![explicit(1, (1 << 24) - 1, 1)], vec![7]);
    let stream = Stream {
        window_bits: 24,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(mb))],
    };
    let out = krapfli::interpret(&stream, &Limits::default()).unwrap();
    assert_eq!(out.len(), 1 << 24);
    let bytes = krapfli::serialize(&stream).unwrap();
    assert_eq!(krapfli::decode(&bytes, &Limits::default()).unwrap(), out);
}

/// More than 2^24 commands in a single-type command split (possible with
/// dictionary references whose transform yields an empty word) passed
/// `interpret`, and `serialize` then wrote a stream that both krapfli and
/// the reference decoder reject: a decoder counts a single-type category
/// down from 2^24 and treats the next symbol as an invalid block switch.
#[test]
fn single_type_split_longer_than_2_pow_24_is_invalid_ir() {
    let id = (0..krapfli::transform::NUM_TRANSFORMS)
        .find(|&id| krapfli::transform::transformed_len(4, id) == Some(0))
        .unwrap();
    // After one literal, max_distance is 1; this is word 0 of length 4 with
    // transform `id`, which produces no output.
    let empty_word = explicit(0, 4, 2 + (id << 10));
    let n = (1usize << 24) + 1;
    let mut commands = Vec::with_capacity(n + 2);
    commands.push(explicit(1, 4, 2 + (id << 10)));
    commands.extend(std::iter::repeat_n(empty_word, n));
    commands.push(Command {
        insert_len: 1,
        copy_len: 0,
        distance: 0,
        dist_symbol: DistSymbol::Implicit,
    });
    let stream = Stream {
        window_bits: 16,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(compressed(
            commands,
            vec![b'a', b'b'],
        )))],
    };
    let invalid = Error::InvalidIr("block longer than a decoder allows");
    assert_eq!(
        krapfli::interpret(&stream, &Limits::default()),
        Err(invalid)
    );
    let opts = SerializeOptions {
        allow_uncompressed: false,
        ..SerializeOptions::default()
    };
    assert_eq!(krapfli::serialize_with(&stream, &opts), Err(invalid));
}

/// Exactly 2^24 commands in a single-type split is the largest valid count.
#[test]
fn single_type_split_of_exactly_2_pow_24_commands_round_trips() {
    let id = (0..krapfli::transform::NUM_TRANSFORMS)
        .find(|&id| krapfli::transform::transformed_len(4, id) == Some(0))
        .unwrap();
    let empty_word = explicit(0, 4, 2 + (id << 10));
    let n = (1usize << 24) - 2;
    let mut commands = Vec::with_capacity(n + 2);
    commands.push(explicit(1, 4, 2 + (id << 10)));
    commands.extend(std::iter::repeat_n(empty_word, n));
    commands.push(Command {
        insert_len: 1,
        copy_len: 0,
        distance: 0,
        dist_symbol: DistSymbol::Implicit,
    });
    assert_eq!(commands.len(), 1 << 24);
    let stream = Stream {
        window_bits: 16,
        meta_blocks: vec![MetaBlock::Compressed(Box::new(compressed(
            commands,
            vec![b'a', b'b'],
        )))],
    };
    let opts = SerializeOptions {
        allow_uncompressed: false,
        ..SerializeOptions::default()
    };
    let bytes = krapfli::serialize_with(&stream, &opts).unwrap();
    assert_eq!(
        krapfli::decode(&bytes, &Limits::default()).unwrap(),
        b"ab".to_vec()
    );
}

/// A stream of `n` one-byte meta-blocks, each declaring 256 literal trees
/// (two-symbol simple codes), so each costs about 650 input bytes but
/// allocates about 330 KiB of prefix code tables while it is decoded.
fn many_tree_stream(n: usize) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(1, 0); // WBITS = 16
    for _ in 0..n {
        w.put(1, 0); // ISLAST
        w.put(2, 0); // MNIBBLES = 4
        w.put(16, 0); // MLEN = 1
        w.put(1, 0); // compressed
        w.put(3, 0); // NBLTYPESL, NBLTYPESI, NBLTYPESD = 1
        w.put(6, 0); // NPOSTFIX = 0, NDIRECT = 0
        w.put(2, 0); // context mode
        w.put(1, 1); // NTREESL = 256
        w.put(3, 7);
        w.put(7, 127);
        w.put(1, 0); // no RLEMAX
        w.put(2, 1); // context map code: simple, one symbol (0)
        w.put(2, 0);
        w.put(8, 0);
        w.put(1, 0); // no IMTF
        w.put(1, 0); // NTREESD = 1
        for _ in 0..256 {
            w.put(2, 1); // simple code with symbols 0 and 1
            w.put(2, 1);
            w.put(8, 0);
            w.put(8, 1);
        }
        w.put(2, 1); // command code: one symbol, 8 (insert 1, copy 2)
        w.put(2, 0);
        w.put(10, 8);
        w.put(2, 1); // distance code: one symbol
        w.put(2, 0);
        w.put(6, 0);
        w.put(1, 0); // the literal 0
    }
    w.put(2, 0b11); // ISLAST, ISLASTEMPTY
    w.finish()
}

/// The memory budget charged every meta-block's code tables cumulatively
/// and never released them, so a valid stream of many small meta-blocks was
/// rejected with `MemoryLimit` although live memory stayed tiny. With the
/// default 4 GiB budget, 20,000 such meta-blocks (a 13 MB stream that the
/// reference decoder accepts) failed; here a 16 MiB budget and 400
/// meta-blocks show the same effect quickly.
#[test]
fn memory_budget_is_not_cumulative_across_meta_blocks() {
    let stream = many_tree_stream(400);
    let expected = vec![0u8; 400];
    assert_eq!(common::ref_decompress(&stream), Some(expected.clone()));
    let limits = Limits {
        max_output_bytes: 1 << 20,
        max_memory_bytes: 16 << 20,
    };
    assert_eq!(krapfli::decode(&stream, &limits), Ok(expected.clone()));
    // Parsing keeps the codes in the IR, but not the decoding tables.
    let (ir, out) = krapfli::parse_with_output(
        &stream,
        &Limits {
            max_output_bytes: 1 << 20,
            max_memory_bytes: 64 << 20,
        },
    )
    .unwrap();
    assert_eq!(out, expected);
    assert_eq!(ir.meta_blocks.len(), 400);
}

/// `DEFAULT_MAX_MEMORY` was the literal `1 << 32`, which does not compile
/// for 32-bit targets such as wasm32; it now saturates to `usize::MAX` there.
#[test]
fn default_memory_limit_value() {
    if usize::BITS > 32 {
        assert_eq!(Limits::DEFAULT_MAX_MEMORY as u64, 1u64 << 32);
    } else {
        assert_eq!(Limits::DEFAULT_MAX_MEMORY, usize::MAX);
    }
}

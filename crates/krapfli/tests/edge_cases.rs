// SPDX-License-Identifier: MIT
//! Edge cases, checked against the reference decoder where it applies.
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
use krapfli::{Error, Limits, dictionary, transform};

/// A single-type compressed meta-block holding `commands` and `literals`.
fn block(commands: Vec<Command>, literals: Vec<u8>) -> MetaBlock {
    let dist = commands
        .iter()
        .filter(|c| c.copy_len != 0 && c.dist_symbol != DistSymbol::Implicit)
        .count() as u32;
    MetaBlock::Compressed(Box::new(CompressedMetaBlock {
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
    }))
}

fn explicit(insert_len: u32, copy_len: u32, distance: u32) -> Command {
    Command {
        insert_len,
        copy_len,
        distance,
        dist_symbol: DistSymbol::Explicit,
    }
}

/// Serializes `stream` and checks that both decoders reproduce `interpret`.
fn check_with_reference(stream: &Stream) -> Vec<u8> {
    let expected = krapfli::interpret(stream, &Limits::default()).unwrap();
    let bytes = krapfli::serialize(stream).unwrap();
    assert_eq!(
        krapfli::decode(&bytes, &Limits::default()).unwrap(),
        expected
    );
    assert_eq!(common::ref_decompress(&bytes), Some(expected.clone()));
    expected
}

#[test]
fn empty_input_and_empty_stream() {
    assert_eq!(
        krapfli::decode(&[], &Limits::default()),
        Err(Error::Truncated)
    );
    assert_eq!(common::ref_decompress(&[]), None);
    assert_eq!(krapfli::decode(&[0x06], &Limits::default()).unwrap(), b"");
    let empty = Stream {
        window_bits: 16,
        meta_blocks: vec![],
    };
    assert_eq!(krapfli::serialize(&empty).unwrap(), vec![0x06]);
    for q in [0, 5, 11] {
        let s = common::ref_compress(b"", q, 22);
        assert_eq!(krapfli::decode(&s, &Limits::default()).unwrap(), b"");
    }
}

#[test]
fn single_byte() {
    for q in [0, 1, 2, 5, 9, 10, 11] {
        let s = common::ref_compress(b"x", q, 22);
        let stream = krapfli::parse(&s, &Limits::default()).unwrap();
        assert_eq!(check_with_reference(&stream), b"x");
    }
    let s = Stream {
        window_bits: 10,
        meta_blocks: vec![block(vec![explicit(1, 0, 0)], b"y".to_vec())],
    };
    assert_eq!(check_with_reference(&s), b"y");
}

#[test]
fn uncompressed_and_empty_meta_blocks() {
    let s = Stream {
        window_bits: 18,
        meta_blocks: vec![
            MetaBlock::Uncompressed(b"hello ".to_vec()),
            MetaBlock::Uncompressed(Vec::new()),
            block(vec![explicit(0, 5, 6)], Vec::new()),
            MetaBlock::Uncompressed(b"!".to_vec()),
        ],
    };
    assert_eq!(check_with_reference(&s), b"hello hello!");
}

/// A stream with a metadata block, an empty metadata block, and data.
fn metadata_stream() -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(1, 0); // WBITS = 16
    // Metadata block with 3 bytes: ISLAST 0, MNIBBLES 3, reserved 0, MSKIPBYTES 1.
    w.put(1, 0);
    w.put(2, 3);
    w.put(1, 0);
    w.put(2, 1);
    w.put(8, 2);
    w.pad_to_byte();
    w.put_bytes(b"abc");
    // Empty metadata block (MSKIPBYTES 0).
    w.put(1, 0);
    w.put(2, 3);
    w.put(1, 0);
    w.put(2, 0);
    w.pad_to_byte();
    // Uncompressed block "hi".
    w.put(1, 0);
    w.put(2, 0);
    w.put(16, 1);
    w.put(1, 1);
    w.pad_to_byte();
    w.put_bytes(b"hi");
    // ISLAST, ISLASTEMPTY.
    w.put(2, 3);
    w.finish()
}

#[test]
fn metadata_blocks_are_skipped() {
    let bytes = metadata_stream();
    assert_eq!(common::ref_decompress(&bytes).as_deref(), Some(&b"hi"[..]));
    let stream = krapfli::parse(&bytes, &Limits::default()).unwrap();
    assert_eq!(
        stream.meta_blocks,
        vec![MetaBlock::Uncompressed(b"hi".to_vec())]
    );
    assert_eq!(check_with_reference(&stream), b"hi");
}

#[test]
fn every_window_size() {
    let data = std::fs::read(common::testdata_dir().join("alice29.txt")).unwrap();
    for w in 10..=24u32 {
        let s = common::ref_compress(&data, 9, w);
        let stream = krapfli::parse(&s, &Limits::default()).unwrap();
        assert_eq!(u32::from(stream.window_bits), w);
        assert!(check_with_reference(&stream) == data, "window {w}");
        let re = krapfli::serialize(&stream).unwrap();
        assert_eq!(
            krapfli::parse(&re, &Limits::default()).unwrap().window_bits,
            stream.window_bits
        );
    }
}

/// Commands referencing a word of every length with every transform.
fn dictionary_commands(max_distance: u32) -> Vec<Command> {
    let mut out = Vec::new();
    for len in dictionary::MIN_WORD_LEN..=dictionary::MAX_WORD_LEN {
        let bits = dictionary::size_bits(len).unwrap();
        for id in 0..transform::NUM_TRANSFORMS {
            let index = (len * 7919 + id * 104_729) % (1 << bits);
            let word = dictionary::word(len, index).unwrap();
            let distance = max_distance + 1 + index + (id << bits);
            if transform::apply(word, id).unwrap().bytes().is_empty() && distance <= 120 {
                continue;
            }
            out.push(explicit(0, len, distance));
        }
    }
    out
}

#[test]
fn dictionary_words_with_every_transform() {
    // The prefix fills the window, so the maximum distance stays fixed.
    let window_bits = 10u8;
    let max_backward = (1u32 << window_bits) - 16;
    let prefix: Vec<u8> = (0..max_backward).map(|i| (i * 31 % 251) as u8).collect();
    let mut commands = dictionary_commands(max_backward);
    commands[0].insert_len = max_backward;
    commands.push(explicit(1, 0, 0));
    let mut literals = prefix;
    literals.push(b'.');
    let s = Stream {
        window_bits,
        meta_blocks: vec![block(commands, literals)],
    };
    let out = check_with_reference(&s);
    assert!(out.len() > 121 * 21 * 4);
}

#[test]
fn distances_at_window_boundary() {
    for window_bits in [10u8, 16, 24] {
        let max_backward = (1u32 << window_bits) - 16;
        let len = max_backward.min(70_000);
        let literals: Vec<u8> = (0..len).map(|i| (i % 253) as u8).collect();
        // Exactly the maximum backward distance (or the whole output so far),
        // then one beyond it, which is dictionary word 0 of length 4.
        let commands = vec![
            explicit(len, 4, len),
            explicit(0, 4, len.min(max_backward) + 1),
            explicit(1, 0, 0),
        ];
        let mut lits = literals;
        lits.push(b'!');
        let s = Stream {
            window_bits,
            meta_blocks: vec![block(commands, lits)],
        };
        check_with_reference(&s);
    }
}

#[test]
fn distance_beyond_output_start_is_dictionary() {
    // At position 3 the maximum distance is 3; distance 4 is dictionary word 0.
    let s = Stream {
        window_bits: 22,
        meta_blocks: vec![block(
            vec![explicit(3, 4, 4), explicit(1, 0, 0)],
            b"abcz".to_vec(),
        )],
    };
    let out = check_with_reference(&s);
    assert_eq!(&out[3..7], dictionary::word(4, 0).unwrap());
}

#[test]
fn truncation_at_every_offset() {
    let data = std::fs::read(common::testdata_dir().join("alice29.txt")).unwrap();
    let data = &data[..20_000];
    for q in [1, 11] {
        let s = common::ref_compress(data, q, 16);
        for cut in 0..s.len() {
            let r = krapfli::decode(&s[..cut], &Limits::default());
            assert!(r.is_err(), "prefix of {cut} bytes accepted");
            if cut % 97 == 0 {
                assert_eq!(common::ref_decompress(&s[..cut]), None);
            }
        }
        // Trailing data after a complete stream is rejected by both.
        let mut extra = s.clone();
        extra.push(0);
        assert_eq!(
            krapfli::decode(&extra, &Limits::default()),
            Err(Error::TrailingData)
        );
        assert_eq!(common::ref_decompress(&extra), None);
    }
}

#[test]
fn limits_are_enforced() {
    let data = vec![b'a'; 100_000];
    let s = common::ref_compress(&data, 5, 16);
    let tight = Limits {
        max_output_bytes: 99_999,
        max_memory_bytes: 1 << 30,
    };
    assert_eq!(krapfli::decode(&s, &tight), Err(Error::OutputLimit));
    let low_memory = Limits {
        max_output_bytes: 1 << 30,
        max_memory_bytes: 1000,
    };
    assert_eq!(krapfli::decode(&s, &low_memory), Err(Error::MemoryLimit));
    assert_eq!(krapfli::decode(&s, &Limits::default()).unwrap(), data);
}

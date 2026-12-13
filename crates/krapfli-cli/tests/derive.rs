// SPDX-License-Identifier: MIT
//! Window-header derivation: the cases where a seed must not be derived, and the
//! boundaries where it must be.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "integration test helpers fail the test by panicking"
)]
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]

use krapfli::Limits;
use krapfli::ir::MetaBlock;
use krapfli_cli::seeds::builtin_stream;
use krapfli_cli::window::{Header, body, body_hash, derive};

fn limits() -> Limits {
    Limits::default()
}

fn stream_of(data: &[u8], lgwin: u8) -> Vec<u8> {
    krapfli::serialize(&builtin_stream(data, lgwin)).unwrap()
}

fn random_bytes(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            u8::try_from((state >> 24) & 0xff).unwrap()
        })
        .collect()
}

fn decodes_to(stream: &[u8], data: &[u8]) -> bool {
    krapfli::decode(stream, &limits()).is_ok_and(|out| out == data)
}

#[test]
fn a_derived_stream_declares_the_new_window_and_decodes_to_the_input() {
    let data = vec![b'a'; 3000];
    let stock = stream_of(&data, 12);
    let derived = derive(&stock, 22, &data, &limits()).unwrap();
    assert_eq!(Header::read(&derived).unwrap().lgwin, 22);
    assert!(decodes_to(&derived, &data));
    assert_eq!(body(&derived), body(&stock));
}

#[test]
fn the_empty_input_derives() {
    let stock = stream_of(&[], 10);
    let derived = derive(&stock, 22, &[], &limits()).unwrap();
    assert!(decodes_to(&derived, &[]));
}

#[test]
fn the_window_must_cover_the_input_exactly_up_to_its_backward_limit() {
    // Window 10 covers 2^10 - 16 = 1008 bytes.
    let fits = vec![b'a'; 1008];
    let stock = stream_of(&fits, 16);
    let derived = derive(&stock, 10, &fits, &limits()).unwrap();
    assert_eq!(Header::read(&derived).unwrap().lgwin, 10);
    assert!(decodes_to(&derived, &fits));
    // One more byte no longer fits, although a literal-only stream would
    // still decode under the smaller header.
    let too_long = vec![b'a'; 1009];
    let stock = stream_of(&too_long, 16);
    assert_eq!(derive(&stock, 10, &too_long, &limits()), None);
    assert!(derive(&stock, 11, &too_long, &limits()).is_some());
}

#[test]
fn a_stock_stream_of_other_data_is_not_derived() {
    let data = vec![b'a'; 500];
    let stock = stream_of(&vec![b'b'; 500], 16);
    assert_eq!(derive(&stock, 22, &data, &limits()), None);
    assert_eq!(derive(&[], 22, &data, &limits()), None);
    assert_eq!(derive(&stock, 25, &vec![b'b'; 500], &limits()), None);
}

#[test]
fn a_stock_stream_with_two_meta_blocks_is_not_derived() {
    let (a, b) = (vec![b'a'; 300], vec![b'b'; 300]);
    let mut stream = builtin_stream(&a, 16);
    stream
        .meta_blocks
        .extend(builtin_stream(&b, 16).meta_blocks);
    let stock = krapfli::serialize(&stream).unwrap();
    let both: Vec<u8> = a.iter().chain(&b).copied().collect();
    assert!(decodes_to(&stock, &both));
    assert_eq!(derive(&stock, 22, &both, &limits()), None);
}

#[test]
fn an_uncompressed_meta_block_only_takes_a_header_of_the_same_length() {
    let data = random_bytes(200, 7);
    let stock = stream_of(&data, 18);
    let parsed = krapfli::parse(&stock, &limits()).unwrap();
    assert!(
        parsed
            .meta_blocks
            .iter()
            .any(|b| matches!(b, MetaBlock::Uncompressed(_))),
        "random data should be stored uncompressed"
    );
    // Windows 18 to 24 all use a 4-bit header: byte alignment is kept.
    let same = derive(&stock, 22, &data, &limits()).unwrap();
    assert_eq!(Header::read(&same).unwrap().lgwin, 22);
    assert!(decodes_to(&same, &data));
    // A 1-bit or 7-bit header would move the aligned bytes.
    assert_eq!(derive(&stock, 16, &data, &limits()), None);
    assert_eq!(derive(&stock, 17, &data, &limits()), None);
    assert_eq!(derive(&stock, 12, &data, &limits()), None);
}

#[test]
fn a_compressed_meta_block_takes_a_header_of_any_length() {
    let data = vec![b'a'; 700];
    for (from, to) in [
        (16u8, 22u8),
        (16, 12),
        (12, 16),
        (18, 17),
        (17, 18),
        (22, 11),
    ] {
        let stock = stream_of(&data, from);
        let derived = derive(&stock, to, &data, &limits())
            .unwrap_or_else(|| panic!("{from} to {to} should derive"));
        assert_eq!(Header::read(&derived).unwrap().lgwin, to);
        assert!(decodes_to(&derived, &data));
    }
}

#[test]
fn an_input_ending_on_an_input_block_boundary_is_not_derived() {
    // Reference input blocks are 2^18 bytes from window 18 up.
    let block = 1usize << 18;
    let on = vec![b'a'; block];
    assert_eq!(derive(&stream_of(&on, 19), 20, &on, &limits()), None);
    let twice = vec![b'a'; 2 * block];
    assert_eq!(derive(&stream_of(&twice, 20), 22, &twice, &limits()), None);
    for len in [block - 1, block + 1] {
        let data = vec![b'a'; len];
        let derived = derive(&stream_of(&data, 20), 22, &data, &limits());
        assert!(derived.is_some(), "length {len}");
    }
}

#[test]
fn body_keys_are_equal_exactly_when_streams_differ_only_in_the_header() {
    let data = vec![b'q'; 400];
    let (a, b) = (stream_of(&data, 14), stream_of(&data, 20));
    assert_ne!(a, b);
    assert_eq!(body(&a), body(&b));
    let other = stream_of(&vec![b'r'; 400], 14);
    assert_ne!(body(&a), body(&other));
    assert_eq!(body_hash(&body(&a).unwrap()), body_hash(&body(&b).unwrap()));
    assert_ne!(
        body_hash(&body(&a).unwrap()),
        body_hash(&body(&other).unwrap())
    );
    assert_ne!(body_hash(&[0]), body_hash(&[1]));
    assert_ne!(body_hash(&[1, 2, 3]), body_hash(&[3, 2, 1]));
}

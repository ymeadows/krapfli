// SPDX-License-Identifier: MIT
//! End-to-end validation: streams built from dictionary matches decode to the
//! input both in the krapfli interpreter and in the reference decoder.
#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    missing_docs
)]

#[path = "dict_common.rs"]
mod common;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command as Process, Stdio};

use krapfli::Limits;
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli_opt::dict::{DictIndex, DictMatch};

/// Path of the reference `brotli` binary; fails clearly if absent.
fn reference_binary() -> PathBuf {
    let path = std::env::var_os("KRAPFLI_REF_BROTLI").map_or_else(
        || common::workspace_root().join("third_party/build/ref/brotli"),
        PathBuf::from,
    );
    assert!(
        path.is_file(),
        "reference brotli binary not found at {} (set KRAPFLI_REF_BROTLI or build third_party/build/ref/brotli)",
        path.display()
    );
    path
}

/// Decompresses with the reference decoder; `None` if it rejects the stream.
fn ref_decompress(stream: &[u8]) -> Option<Vec<u8>> {
    let mut child = Process::new(reference_binary())
        .args(["-d", "-c"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to start reference brotli");
    let mut stdin = child.stdin.take().unwrap();
    let data = stream.to_vec();
    let writer = std::thread::spawn(move || {
        let _ignored = stdin.write_all(&data);
    });
    let out = child.wait_with_output().unwrap();
    writer.join().unwrap();
    out.status.success().then_some(out.stdout)
}

/// Builds a one-meta-block stream from literals and dictionary references.
struct Builder {
    max_backward: u32,
    commands: Vec<Command>,
    literals: Vec<u8>,
    pending: u32,
    produced: u32,
    dict_refs: u32,
}

impl Builder {
    fn new(window_bits: u8) -> Self {
        Self {
            max_backward: (1u32 << window_bits) - 16,
            commands: Vec::new(),
            literals: Vec::new(),
            pending: 0,
            produced: 0,
            dict_refs: 0,
        }
    }

    fn literal(&mut self, b: u8) {
        self.literals.push(b);
        self.pending += 1;
        self.produced += 1;
    }

    fn dict(&mut self, m: &DictMatch) {
        let max_distance = self.produced.min(self.max_backward);
        self.commands.push(Command {
            insert_len: self.pending,
            copy_len: m.copy_len,
            distance: m.distance(max_distance).unwrap(),
            dist_symbol: DistSymbol::Explicit,
        });
        self.pending = 0;
        self.produced += m.len;
        self.dict_refs += 1;
    }

    fn finish(mut self, window_bits: u8) -> (Stream, u32) {
        if self.pending > 0 {
            self.commands.push(Command {
                insert_len: self.pending,
                copy_len: 0,
                distance: 0,
                dist_symbol: DistSymbol::Implicit,
            });
        }
        let mb = CompressedMetaBlock {
            literal_split: BlockSplit::single(self.literals.len() as u32),
            command_split: BlockSplit::single(self.commands.len() as u32),
            distance_split: BlockSplit::single(self.dict_refs),
            commands: self.commands,
            literals: self.literals,
            distance_params: DistanceParams::default(),
            context_modes: vec![ContextMode::Lsb6],
            literal_context_map: vec![0; 64],
            distance_context_map: vec![0; 4],
            codes: None,
        };
        let stream = Stream {
            window_bits,
            meta_blocks: vec![MetaBlock::Compressed(Box::new(mb))],
        };
        (stream, self.dict_refs)
    }
}

/// Greedy parse: at each position take the match `choose` picks, else a literal.
fn parse_with(
    data: &[u8],
    window_bits: u8,
    choose: impl Fn(usize, &[DictMatch]) -> Option<DictMatch>,
) -> (Stream, u32) {
    let index = DictIndex::shared().unwrap();
    let mut b = Builder::new(window_bits);
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        out.clear();
        index.matches_at_per_transform(data, pos, &mut out);
        if let Some(m) = choose(pos, &out) {
            common::verify(data, pos, &m);
            b.dict(&m);
            pos += m.len as usize;
        } else {
            b.literal(data[pos]);
            pos += 1;
        }
    }
    b.finish(window_bits)
}

fn round_trip(data: &[u8], stream: &Stream) {
    let decoded = krapfli::interpret(stream, &Limits::default()).expect("interpreter rejected");
    assert!(decoded == data, "interpreter output differs");
    let bytes = krapfli::serialize(stream).expect("serialize failed");
    let reference = ref_decompress(&bytes).expect("reference decoder rejected the stream");
    assert!(reference == data, "reference decoder output differs");
}

fn longest(_: usize, ms: &[DictMatch]) -> Option<DictMatch> {
    ms.iter()
        .copied()
        .filter(|m| m.len >= 4)
        .max_by_key(|m| (m.len, u32::MAX - m.word_offset))
}

#[test]
fn alice_greedy_longest() {
    let data = common::read(common::ALICE);
    let data = &data[..40_000];
    for window_bits in [10u8, 22] {
        let (stream, refs) = parse_with(data, window_bits, longest);
        assert!(refs > 1000, "{refs}");
        round_trip(data, &stream);
    }
}

#[test]
fn html_greedy_longest() {
    let Some(data) = common::read_corpus(common::HTML) else {
        return;
    };
    let data = &data[..30_000];
    let (stream, refs) = parse_with(data, 16, longest);
    assert!(refs > 500, "{refs}");
    round_trip(data, &stream);
}

/// Every one of the 121 transforms is used by a command in a decoded stream.
#[test]
fn synthetic_every_transform() {
    let (data, pieces) = common::synthetic(7, 121 * 4);
    let starts: std::collections::HashMap<usize, common::Piece> =
        pieces.iter().map(|p| (p.start, *p)).collect();
    for window_bits in [10u8, 18, 24] {
        let used = std::cell::RefCell::new([0u32; 121]);
        let (stream, refs) = parse_with(&data, window_bits, |pos, ms| {
            let p = starts.get(&pos)?;
            let m = ms.iter().copied().find(|m| {
                m.len == p.len && m.copy_len == p.copy_len && m.transform_id() == p.transform
            })?;
            used.borrow_mut()[m.transform_id() as usize] += 1;
            Some(m)
        });
        assert_eq!(refs as usize, pieces.len());
        assert!(used.borrow().iter().all(|&n| n > 0));
        round_trip(&data, &stream);
    }
}

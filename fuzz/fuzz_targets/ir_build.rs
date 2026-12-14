#![no_main]
// SPDX-License-Identifier: MIT
//! Valid-by-construction IR with wide parameter ranges (up to 256 block
//! types and trees, all context modes, NPOSTFIX/NDIRECT extremes, dictionary
//! words with every transform, cache codes), checked through serialize,
//! both decoders, cost accounting, and the kept-codes path.
use krapfli::distance::DistanceCache;
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, ContextMode, DistSymbol, DistanceParams, MetaBlock,
    Stream,
};
use krapfli::{BlockEncoding, Limits, MetaBlockEnv};
use krapfli_fuzz::{RefResult, ref_decode};
use libfuzzer_sys::fuzz_target;

/// Largest input processed (CI also passes `-max_len`). Longer inputs only add commands and
/// parameter draws past what the generator below uses, so they cost time without new coverage.
const MAX_INPUT: usize = 4096;
/// Cap on the decoded size of the generated stream. The generator can reach long copies
/// (above 2,118 bytes) and long inserts (above 22,594 bytes), the interesting length classes,
/// well inside this; serialization cost grows with the decoded size.
const MAX_OUT: u64 = 1 << 18;
const CAP: usize = MAX_OUT as usize;

struct In<'a>(&'a [u8]);
impl In<'_> {
    fn u8(&mut self) -> u8 {
        match self.0.split_first() {
            Some((&b, r)) => {
                self.0 = r;
                b
            }
            None => 0,
        }
    }
    fn u16(&mut self) -> u32 {
        u32::from(self.u8()) | u32::from(self.u8()) << 8
    }
    fn below(&mut self, n: u32) -> u32 {
        if n <= 1 {
            0
        } else {
            (self.u16() | u32::from(self.u8()) << 16) % n
        }
    }
    fn done(&self) -> bool {
        self.0.is_empty()
    }
}

struct St {
    out: Vec<u8>,
    cache: DistanceCache,
    max_backward: u32,
}

fn num_types(inp: &mut In<'_>) -> u16 {
    match inp.u8() {
        0..=120 => 1,
        121..=200 => 2 + u16::from(inp.u8() % 3),
        201..=245 => 1 + u16::from(inp.u8()),
        _ => 256,
    }
}

fn split(inp: &mut In<'_>, count: u32, n: u16) -> BlockSplit {
    if count == 0 || n == 1 {
        let mut s = BlockSplit::single(count);
        s.num_types = n;
        return s;
    }
    let mut s = BlockSplit {
        num_types: n,
        types: vec![0],
        lengths: vec![],
    };
    let mut left = count;
    let mut first = true;
    while left > 0 {
        let len = match inp.u8() % 4 {
            0 => 1,
            1 => 1 + inp.below(4),
            2 => 1 + inp.below(64),
            _ => left,
        }
        .min(left);
        if !first {
            let t = if inp.u8() < 40 {
                *s.types.last().unwrap()
            } else {
                inp.below(u32::from(n)) as u8
            };
            s.types.push(t);
        }
        first = false;
        s.lengths.push(len);
        left -= len;
    }
    s
}

fn map(inp: &mut In<'_>, size: usize) -> Vec<u8> {
    let trees = match inp.u8() {
        0..=100 => 1,
        101..=220 => 2 + u32::from(inp.u8() % 6),
        _ => 1 + u32::from(inp.u8()),
    };
    let style = inp.u8() % 4;
    (0..size)
        .map(|i| match style {
            0 => (i as u32 % trees) as u8,
            1 => {
                if inp.u8() < 200 {
                    0
                } else {
                    inp.below(trees) as u8
                }
            }
            2 => ((i / 64) as u32 % trees) as u8,
            _ => inp.below(trees) as u8,
        })
        .collect()
}

/// Appends one command; returns false when the meta-block should end.
fn command(
    inp: &mut In<'_>,
    st: &mut St,
    mb: &mut CompressedMetaBlock,
    produced: &mut u32,
) -> bool {
    let insert = match inp.u8() % 8 {
        0..=3 => inp.below(4),
        4 | 5 => inp.below(40),
        6 => inp.below(2000),
        _ => {
            if inp.u8() == 0 {
                22594 + inp.below(70000)
            } else {
                inp.below(300)
            }
        }
    };
    if (*produced as u64) + u64::from(insert) + 64 > MAX_OUT {
        return false;
    }
    for _ in 0..insert {
        let b = if inp.u8() < 128 {
            b'a' + inp.u8() % 4
        } else {
            inp.u8()
        };
        mb.literals.push(b);
        st.out.push(b);
    }
    *produced += insert;
    let pos = u32::try_from(st.out.len()).unwrap();
    let max_distance = pos.min(st.max_backward);
    let kind = inp.u8() % 8;
    let (copy_len, distance, out_len) = if kind < 5 && max_distance > 0 {
        let d = match inp.u8() % 4 {
            0 => (1 + inp.below(4)).min(max_distance),
            1 => max_distance,
            2 => st.cache.0[usize::from(inp.u8() % 4)].min(max_distance),
            _ => 1 + inp.below(max_distance),
        };
        let len = match inp.u8() % 6 {
            0 => 2 + inp.below(4),
            1..=3 => 2 + inp.below(30),
            4 => 2 + inp.below(3000),
            _ => {
                if inp.u8() == 0 {
                    2118 + inp.below(200_000)
                } else {
                    6 + inp.below(200)
                }
            }
        };
        (len, d, len)
    } else if kind < 7 {
        let len = 4 + inp.below(21);
        let bits = krapfli::dictionary::size_bits(len).unwrap();
        let idx = inp.below(1 << bits);
        let t = if inp.u8() < 100 { 0 } else { inp.below(121) };
        let Some(n) = krapfli::transform::transformed_len(len as usize, t) else {
            return false;
        };
        let d = max_distance + 1 + idx + (t << bits);
        if n == 0 && d <= 120 {
            return false;
        }
        (len, d, u32::try_from(n).unwrap())
    } else {
        return false;
    };
    if u64::from(*produced) + u64::from(out_len) > MAX_OUT {
        return false;
    }
    let ins_code = krapfli::tables::find_code(&krapfli::tables::INSERT_LENGTH, insert).unwrap();
    let copy_code = krapfli::tables::find_code(&krapfli::tables::COPY_LENGTH, copy_len).unwrap();
    // Choose the distance symbol.
    let mut options = vec![];
    if distance == st.cache.0[0] && ins_code < 8 && copy_code < 16 {
        options.push(DistSymbol::Implicit);
    }
    for k in 0..16u8 {
        if st.cache.resolve(k) == Some(distance) {
            options.push(DistSymbol::Cache(k));
        }
    }
    if mb.distance_params.encode(distance).is_some() {
        options.push(DistSymbol::Explicit);
    }
    if options.is_empty() {
        return false;
    }
    let sym = options[usize::from(inp.u8()) % options.len()];
    let dict = distance > max_distance;
    if dict {
        let word = krapfli::dictionary::word(
            copy_len,
            (distance - max_distance - 1)
                & ((1 << krapfli::dictionary::size_bits(copy_len).unwrap()) - 1),
        )
        .unwrap();
        let t = (distance - max_distance - 1) >> krapfli::dictionary::size_bits(copy_len).unwrap();
        st.out
            .extend_from_slice(krapfli::transform::apply(word, t).unwrap().bytes());
    } else {
        let start = st.out.len() - distance as usize;
        for i in 0..copy_len as usize {
            let b = st.out[start + i];
            st.out.push(b);
        }
        if !matches!(sym, DistSymbol::Implicit | DistSymbol::Cache(0)) {
            st.cache.push(distance);
        }
    }
    *produced += out_len;
    mb.commands.push(Command {
        insert_len: insert,
        copy_len,
        distance,
        dist_symbol: sym,
    });
    true
}

fn compressed(inp: &mut In<'_>, st: &mut St) -> CompressedMetaBlock {
    let npostfix = inp.u8() % 4;
    let ndirect = (inp.u8() % 16) << npostfix;
    let mut mb = CompressedMetaBlock {
        commands: vec![],
        literals: vec![],
        distance_params: DistanceParams::new(npostfix, ndirect).unwrap(),
        literal_split: BlockSplit::default(),
        command_split: BlockSplit::default(),
        distance_split: BlockSplit::default(),
        context_modes: vec![],
        literal_context_map: vec![],
        distance_context_map: vec![],
        codes: None,
    };
    let mut produced = 0u32;
    let mut last_out = produced;
    let n = 1 + inp.u8() % 40;
    for _ in 0..n {
        let before = produced;
        let (nl, no) = (mb.literals.len(), st.out.len());
        if inp.done() || !command(inp, st, &mut mb, &mut produced) {
            mb.literals.truncate(nl);
            st.out.truncate(no);
            break;
        }
        // Output of the copy part only: a final copy must produce something.
        last_out = produced - before - mb.commands.last().map_or(0, |c| c.insert_len);
    }
    let need_final = mb.commands.is_empty() || last_out == 0 || inp.u8() < 100;
    if need_final {
        let len = 1 + inp.below(5);
        for _ in 0..len {
            let b = inp.u8();
            mb.literals.push(b);
            st.out.push(b);
        }
        mb.commands.push(Command {
            insert_len: len,
            copy_len: 0,
            distance: 0,
            dist_symbol: DistSymbol::Implicit,
        });
    }
    let lits = mb.literals.len() as u32;
    let cmds = mb.commands.len() as u32;
    let dists = mb
        .commands
        .iter()
        .filter(|c| c.copy_len != 0 && c.dist_symbol != DistSymbol::Implicit)
        .count() as u32;
    let (nl, nc, nd) = (num_types(inp), num_types(inp), num_types(inp));
    mb.literal_split = split(inp, lits, nl);
    mb.command_split = split(inp, cmds, nc);
    mb.distance_split = split(inp, dists, nd);
    mb.context_modes = (0..nl)
        .map(|_| ContextMode::from_bits(u32::from(inp.u8())))
        .collect();
    mb.literal_context_map = map(inp, 64 * usize::from(nl));
    mb.distance_context_map = map(inp, 4 * usize::from(nd));
    mb
}

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_INPUT {
        return;
    }
    let mut inp = In(data);
    let window_bits = 10 + inp.u8() % 15;
    let mut st = St {
        out: vec![],
        cache: DistanceCache::default(),
        max_backward: (1 << window_bits) - 16,
    };
    let mut meta_blocks = vec![];
    for _ in 0..1 + inp.u8() % 3 {
        if inp.u8() < 20 {
            let n = usize::from(inp.u8());
            let bytes: Vec<u8> = (0..n).map(|_| inp.u8()).collect();
            st.out.extend_from_slice(&bytes);
            meta_blocks.push(MetaBlock::Uncompressed(bytes));
        } else {
            meta_blocks.push(MetaBlock::Compressed(Box::new(compressed(
                &mut inp, &mut st,
            ))));
        }
    }
    let mut stream = Stream {
        window_bits,
        meta_blocks,
    };
    let limits = Limits {
        max_output_bytes: CAP,
        max_memory_bytes: 1 << 29,
    };
    let (out, traces) = match krapfli::interpret::execute(&stream, &limits) {
        Ok(x) => x,
        Err(e) => {
            if std::env::var_os("IRDUMP").is_some() {
                for m in &stream.meta_blocks {
                    if let MetaBlock::Compressed(c) = m {
                        eprintln!("MB lits={} cmds:", c.literals.len());
                        for cmd in &c.commands {
                            eprintln!("  {cmd:?}");
                        }
                    } else {
                        eprintln!("UNC");
                    }
                }
            }
            panic!("valid-by-construction IR rejected: {e:?}")
        }
    };
    assert!(out == st.out, "interpret output differs from model");
    // One pass over a small option set. The first option writes codes that are then adopted, so
    // the later `keep_codes` options exercise the kept-codes path; no second pass is needed.
    if krapfli_fuzz::one_in(data, 16, 2) && krapfli_fuzz::search_affordable(&stream, out.len()) {
        krapfli_fuzz::assert_strongest_not_larger(&stream);
    }
    // The cost accounting checks (`stream_bits`, `meta_block_cost`) each repeat the whole
    // encoding plan, tripling the cost of an option; run them on one input in 8.
    let deep = krapfli_fuzz::one_in(data, 8, 3);
    for opts in krapfli_fuzz::options_for_stream(data, &stream, out.len()) {
        let (bytes, reports) =
            krapfli::serialize_report(&stream, &opts).unwrap_or_else(|e| panic!("serialize {e:?}"));
        let back = krapfli::decode(&bytes, &limits).unwrap_or_else(|e| panic!("own decode {e:?}"));
        assert!(back == out, "own decode differs");
        match ref_decode(&bytes, out.len()) {
            RefResult::Ok(r) => assert!(r == out, "reference output differs"),
            other => panic!("reference rejects: {other:?}"),
        }
        if deep {
            assert_eq!(
                krapfli::stream_bits(&stream, &opts).unwrap(),
                bytes.len() as u64 * 8
            );
            for ((mb, report), trace) in stream.meta_blocks.iter().zip(&reports).zip(&traces) {
                let MetaBlock::Compressed(c) = mb else {
                    continue;
                };
                if report.encoding != BlockEncoding::Compressed {
                    continue;
                }
                let env = MetaBlockEnv {
                    data: &out,
                    start: trace.start,
                    window_bits,
                };
                assert_eq!(
                    krapfli::meta_block_cost(c, &env, &opts).unwrap().total(),
                    report.bits,
                    "cost"
                );
            }
        }
        if !opts.allow_uncompressed && !opts.keep_codes {
            // Adopt the codes the serializer wrote, then exercise the kept path.
            let parsed = krapfli::parse(&bytes, &limits).unwrap();
            let mut it = parsed.meta_blocks.iter().filter_map(|m| match m {
                MetaBlock::Compressed(c) => Some(c.codes.clone()),
                MetaBlock::Uncompressed(_) => None,
            });
            for m in &mut stream.meta_blocks {
                if let MetaBlock::Compressed(c) = m {
                    if let Some(codes) = it.next() {
                        c.codes = codes;
                    }
                }
            }
        }
    }
});

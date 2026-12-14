#![no_main]
// SPDX-License-Identifier: MIT
//! Parse a seed stream, mutate the IR with fuzzer bytes, then check that
//! serialize, interpret, and meta_block_cost never panic, and that whenever
//! serialize succeeds the stream decodes (both decoders) to interpret's output.
use krapfli::ir::{
    BlockSplit, Command, CompressedMetaBlock, DistSymbol, MetaBlock, PrefixCode, Stream,
};
use krapfli::{BlockEncoding, Error, Limits, MetaBlockEnv, SerializeOptions};
use krapfli_fuzz::{RefResult, ref_decode};
use libfuzzer_sys::fuzz_target;

/// Largest input processed (the seed stream plus mutation bytes); CI also passes `-max_len`.
const MAX_INPUT: usize = 16384;
/// Cap on decoded size. Serialization cost grows with it, and the seed streams' structure
/// (not their size) is what the mutations exercise.
const CAP: usize = 1 << 20;

struct Bytes<'a>(&'a [u8]);
impl Bytes<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    fn idx(&mut self, n: usize) -> Option<usize> {
        if n == 0 {
            return None;
        }
        let a = usize::from(self.u8()?);
        let b = usize::from(self.u8()?);
        Some((a << 8 | b) % n)
    }
    fn val(&mut self) -> Option<u32> {
        const INTERESTING: [u32; 24] = [
            0,
            1,
            2,
            3,
            4,
            5,
            6,
            9,
            10,
            16,
            24,
            25,
            120,
            121,
            130,
            1 << 16,
            1 << 24,
            (1 << 24) + 1,
            16_799_809,
            16_799_810,
            16_779_333,
            16_779_334,
            u32::MAX,
            22594,
        ];
        let sel = self.u8()?;
        if sel < 200 {
            Some(INTERESTING[usize::from(sel) % INTERESTING.len()])
        } else {
            let mut v = 0u32;
            for _ in 0..4 {
                v = v << 8 | u32::from(self.u8()?);
            }
            Some(v)
        }
    }
}

fn compressed<'a>(s: &'a mut Stream, b: &mut Bytes<'_>) -> Option<&'a mut CompressedMetaBlock> {
    let n = s.meta_blocks.len();
    let i = b.idx(n)?;
    match s.meta_blocks.get_mut(i)? {
        MetaBlock::Compressed(c) => Some(c),
        MetaBlock::Uncompressed(_) => None,
    }
}

fn mutate_split(sp: &mut BlockSplit, b: &mut Bytes<'_>) -> Option<()> {
    match b.u8()? % 6 {
        0 => sp.num_types = u16::from(b.u8()?) + u16::from(b.u8()? & 1) * 256,
        1 => {
            let i = b.idx(sp.types.len())?;
            sp.types[i] = b.u8()?;
        }
        2 => {
            let i = b.idx(sp.lengths.len())?;
            sp.lengths[i] = b.val()?;
        }
        3 => {
            sp.types.push(b.u8()?);
            sp.lengths.push(b.val()?);
        }
        4 => {
            sp.types.pop();
            sp.lengths.pop();
        }
        _ => {
            // Split the last block in two with a new type.
            let last = sp.lengths.last_mut()?;
            if *last >= 2 {
                let half = *last / 2;
                *last -= half;
                sp.lengths.push(half);
                let t = b.u8()? % u8::try_from(sp.num_types.min(255)).ok()?.max(1);
                sp.types.push(t);
            }
        }
    }
    Some(())
}

fn mutate_code(code: &mut PrefixCode, b: &mut Bytes<'_>) -> Option<()> {
    match code {
        PrefixCode::Single(s) => *s = u16::from(b.u8()?) | u16::from(b.u8()? & 1) << 8,
        PrefixCode::Lengths(l) => match b.u8()? % 4 {
            0 => {
                let i = b.idx(l.len())?;
                l[i] = b.u8()? % 17;
            }
            1 => {
                l.pop();
            }
            2 => l.push(b.u8()? % 16),
            _ => *code = PrefixCode::Single(u16::from(b.u8()?)),
        },
    }
    Some(())
}

fn mutate_codes(c: &mut CompressedMetaBlock, b: &mut Bytes<'_>) -> Option<()> {
    let codes = c.codes.as_mut()?;
    match b.u8()? % 6 {
        0 => {
            let i = b.idx(codes.literal.len())?;
            mutate_code(&mut codes.literal[i], b)?;
        }
        1 => {
            let i = b.idx(codes.command.len())?;
            mutate_code(&mut codes.command[i], b)?;
        }
        2 => {
            let i = b.idx(codes.distance.len())?;
            mutate_code(&mut codes.distance[i], b)?;
        }
        3 => {
            let sw = [
                &mut codes.literal_switch,
                &mut codes.command_switch,
                &mut codes.distance_switch,
            ];
            let k = usize::from(b.u8()? % 3);
            let [a, bb, cc] = sw;
            let s = [a, bb, cc].into_iter().nth(k)?;
            let s = s.as_mut()?;
            if b.u8()? & 1 == 0 {
                mutate_code(&mut s.types, b)?;
            } else {
                mutate_code(&mut s.counts, b)?;
            }
        }
        4 => {
            codes.literal.pop();
            codes.distance.pop();
        }
        _ => {
            codes.literal_switch = None;
            codes.command_switch = None;
        }
    }
    Some(())
}

fn fix_splits(c: &mut CompressedMetaBlock) {
    let lits = u32::try_from(c.literals.len()).unwrap_or(u32::MAX);
    let cmds = u32::try_from(c.commands.len()).unwrap_or(u32::MAX);
    let dists = c
        .commands
        .iter()
        .filter(|x| x.copy_len != 0 && x.dist_symbol != DistSymbol::Implicit)
        .count();
    c.literal_split = BlockSplit::single(lits);
    c.command_split = BlockSplit::single(cmds);
    c.distance_split = BlockSplit::single(u32::try_from(dists).unwrap_or(u32::MAX));
    c.context_modes.truncate(1);
    c.literal_context_map.truncate(64);
    c.distance_context_map.truncate(4);
    c.literal_context_map.iter_mut().for_each(|x| *x = 0);
    c.distance_context_map.iter_mut().for_each(|x| *x = 0);
}

fn mutate_once(s: &mut Stream, b: &mut Bytes<'_>) -> Option<()> {
    let op = b.u8()? % 22;
    match op {
        0..=3 => {
            let c = compressed(s, b)?;
            let i = b.idx(c.commands.len())?;
            let cmd = &mut c.commands[i];
            match op {
                0 => cmd.insert_len = b.val()?,
                1 => cmd.copy_len = b.val()?,
                2 => cmd.distance = b.val()?,
                _ => {
                    cmd.dist_symbol = match b.u8()? % 3 {
                        0 => DistSymbol::Implicit,
                        1 => DistSymbol::Cache(b.u8()? % 17),
                        _ => DistSymbol::Explicit,
                    }
                }
            }
        }
        4 => {
            let c = compressed(s, b)?;
            let i = b.idx(c.commands.len())?;
            c.commands.remove(i);
        }
        5 => {
            let c = compressed(s, b)?;
            let i = b.idx(c.commands.len())?;
            let cmd = c.commands[i];
            c.commands.insert(i, cmd);
        }
        6 => {
            let c = compressed(s, b)?;
            match b.u8()? % 3 {
                0 => c.literals.push(b.u8()?),
                1 => {
                    c.literals.pop();
                }
                _ => {
                    let i = b.idx(c.literals.len())?;
                    c.literals[i] = b.u8()?;
                }
            }
        }
        7 => {
            let c = compressed(s, b)?;
            mutate_split(&mut c.literal_split, b)?;
        }
        8 => {
            let c = compressed(s, b)?;
            mutate_split(&mut c.command_split, b)?;
        }
        9 => {
            let c = compressed(s, b)?;
            mutate_split(&mut c.distance_split, b)?;
        }
        10 => {
            let c = compressed(s, b)?;
            match b.u8()? % 3 {
                0 => c
                    .context_modes
                    .push(krapfli::ir::ContextMode::from_bits(u32::from(b.u8()?))),
                1 => {
                    c.context_modes.pop();
                }
                _ => {
                    let i = b.idx(c.context_modes.len())?;
                    c.context_modes[i] = krapfli::ir::ContextMode::from_bits(u32::from(b.u8()?));
                }
            }
        }
        11 => {
            let c = compressed(s, b)?;
            match b.u8()? % 3 {
                0 => {
                    let i = b.idx(c.literal_context_map.len())?;
                    c.literal_context_map[i] = b.u8()?;
                }
                1 => c
                    .literal_context_map
                    .resize(c.literal_context_map.len() + 64, b.u8()?),
                _ => c
                    .literal_context_map
                    .truncate(c.literal_context_map.len().saturating_sub(64)),
            }
        }
        12 => {
            let c = compressed(s, b)?;
            match b.u8()? % 3 {
                0 => {
                    let i = b.idx(c.distance_context_map.len())?;
                    c.distance_context_map[i] = b.u8()?;
                }
                1 => c
                    .distance_context_map
                    .resize(c.distance_context_map.len() + 4, b.u8()?),
                _ => c
                    .distance_context_map
                    .truncate(c.distance_context_map.len().saturating_sub(4)),
            }
        }
        13 => {
            let c = compressed(s, b)?;
            c.distance_params.npostfix = b.u8()? % 5;
            c.distance_params.ndirect = b.u8()?;
        }
        14 => {
            let c = compressed(s, b)?;
            c.codes = None;
        }
        15 => {
            let c = compressed(s, b)?;
            mutate_codes(c, b)?;
        }
        16 => s.window_bits = b.u8()? % 27,
        17 => {
            let i = b.idx(s.meta_blocks.len())?;
            s.meta_blocks.remove(i);
        }
        18 => {
            let i = b.idx(s.meta_blocks.len())?;
            let m = s.meta_blocks[i].clone();
            s.meta_blocks.insert(i, m);
        }
        19 => {
            let n = usize::from(b.u8()?);
            let fill = b.u8()?;
            let at = b.idx(s.meta_blocks.len() + 1).unwrap_or(0);
            s.meta_blocks.insert(
                at.min(s.meta_blocks.len()),
                MetaBlock::Uncompressed(vec![fill; n]),
            );
        }
        20 => {
            let c = compressed(s, b)?;
            fix_splits(c);
        }
        _ => {
            // Append a command; keep it last-compatible by moving an insert-only tail.
            let c = compressed(s, b)?;
            let cmd = Command {
                insert_len: b.val()? % 64,
                copy_len: b.val()?,
                distance: b.val()?,
                dist_symbol: if b.u8()? & 1 == 0 {
                    DistSymbol::Explicit
                } else {
                    DistSymbol::Cache(b.u8()? % 16)
                },
            };
            let at = b
                .idx(c.commands.len() + 1)
                .unwrap_or(0)
                .min(c.commands.len());
            for _ in 0..cmd.insert_len {
                c.literals.push(b'a');
            }
            c.commands.insert(at, cmd);
            fix_splits(c);
        }
    }
    Some(())
}

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 || data.len() > MAX_INPUT {
        return;
    }
    let n = usize::from(u16::from_le_bytes([data[0], data[1]]));
    let rest = &data[2..];
    let (seed, muts) = rest.split_at(n.min(rest.len()));
    let limits = Limits {
        max_output_bytes: CAP,
        max_memory_bytes: 1 << 28,
    };
    let Ok(mut stream) = krapfli::parse(seed, &limits) else {
        return;
    };
    let mut b = Bytes(muts);
    for _ in 0..8 {
        if mutate_once(&mut stream, &mut b).is_none() && b.0.is_empty() {
            break;
        }
    }
    let interp = krapfli::interpret::execute(&stream, &limits);
    let out_len = interp.as_ref().map_or(0, |(out, _)| out.len());
    // `stream_bits` and `meta_block_cost` each repeat the whole encoding plan, so the checks on
    // them run on one input in 4, and always when serialization fails (to compare the errors).
    let deep = krapfli_fuzz::one_in(data, 4, 3);
    if interp.is_ok()
        && krapfli_fuzz::one_in(data, 16, 2)
        && krapfli_fuzz::search_affordable(&stream, out_len)
    {
        krapfli_fuzz::assert_strongest_not_larger(&stream);
    }
    for opts in krapfli_fuzz::options_for_stream(data, &stream, out_len) {
        let ser = krapfli::serialize_report(&stream, &opts);
        let bits = if deep || ser.is_err() {
            krapfli::stream_bits(&stream, &opts)
        } else {
            Ok(ser
                .as_ref()
                .map_or(0, |(b, _)| u64::try_from(b.len()).unwrap() * 8))
        };
        match (&interp, &ser) {
            (Ok((out, traces)), Ok((bytes, reports))) => {
                assert_eq!(
                    bits.ok(),
                    Some(u64::try_from(bytes.len()).unwrap() * 8),
                    "stream_bits"
                );
                let back = krapfli::decode(bytes, &limits);
                assert!(
                    back.as_ref() == Ok(out),
                    "own decode differs: {:?}",
                    back.as_ref().map(|v| v.len())
                );
                match ref_decode(bytes, CAP) {
                    RefResult::Ok(r) => assert!(&r == out, "reference output differs"),
                    other => panic!("reference rejects serialized IR: {other:?}"),
                }
                for ((mb, report), trace) in stream.meta_blocks.iter().zip(reports).zip(traces) {
                    if !deep {
                        break;
                    }
                    let MetaBlock::Compressed(c) = mb else {
                        continue;
                    };
                    let env = MetaBlockEnv {
                        data: out,
                        start: trace.start,
                        window_bits: stream.window_bits,
                    };
                    let cost = krapfli::meta_block_cost(c, &env, &opts);
                    if report.encoding == BlockEncoding::Compressed {
                        assert_eq!(cost.map(|c| c.total()).ok(), Some(report.bits), "cost");
                    }
                }
            }
            (Err(Error::OutputLimit | Error::MemoryLimit), _) => {}
            (Err(e), Ok(_)) => panic!("serialize accepted IR that interpret rejects: {e:?}"),
            (Ok(_), Err(e)) => panic!("interpret accepts but serialize fails: {e:?}"),
            (Err(_), Err(_)) => {
                assert!(bits.is_err(), "stream_bits ok on invalid IR");
            }
        }
    }
    // Hostile env for meta_block_cost.
    if let Some(MetaBlock::Compressed(c)) = stream.meta_blocks.first() {
        let junk = [0u8; 64];
        let start = b.u8().map_or(0, usize::from);
        let env = MetaBlockEnv {
            data: &junk,
            start,
            window_bits: b.u8().unwrap_or(16),
        };
        let _ = krapfli::meta_block_cost(c, &env, &SerializeOptions::default());
    }
});

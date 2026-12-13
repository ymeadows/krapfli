#![no_main]
// SPDX-License-Identifier: MIT
//! Structure-aware differential fuzzing: fuzzer bytes drive a generator that
//! writes RFC 7932 streams field by field (with deliberate violations), and
//! krapfli's decoder must agree with the upstream C decoder.
use krapfli::bit_writer::{BitSink, BitWriter};
use krapfli::distance::DistanceCache;
use krapfli::tables::{BLOCK_LENGTH, COPY_LENGTH, INSERT_LENGTH, split_command};
use krapfli::{Error, Limits};
use krapfli_fuzz::{RefResult, ref_decode};
use libfuzzer_sys::fuzz_target;

const CAP: usize = 1 << 21;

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
    fn bits(&mut self, n: u32) -> u64 {
        let mut v = 0u64;
        for i in 0..n.div_ceil(8) {
            v |= u64::from(self.u8()) << (8 * i);
        }
        if n >= 64 { v } else { v & ((1u64 << n) - 1) }
    }
    fn below(&mut self, n: u32) -> u32 {
        if n <= 1 {
            return 0;
        }
        let v = u32::from(self.u8()) | u32::from(self.u8()) << 8;
        v % n
    }
    /// True with probability about k/256.
    fn rare(&mut self, k: u8) -> bool {
        self.u8() < k
    }
    fn done(&self) -> bool {
        self.0.is_empty()
    }
}

fn alphabet_bits(size: u32) -> u32 {
    32 - (size - 1).leading_zeros()
}

/// A prefix code as written: lengths and canonical (bit-reversed) codes per symbol.
#[derive(Clone)]
struct Code {
    syms: Vec<u16>,
    lens: Vec<u8>,
    codes: Vec<u16>,
}
impl Code {
    fn single(s: u16) -> Self {
        Self {
            syms: vec![s],
            lens: vec![0],
            codes: vec![0],
        }
    }
    fn from_lengths(pairs: &[(u16, u8)]) -> Self {
        // Canonical: sort by (len, sym).
        let mut v: Vec<(u8, u16)> = pairs.iter().map(|&(s, l)| (l, s)).collect();
        v.sort_unstable();
        let mut code = 0u32;
        let mut prev_len = 0u8;
        let mut out = Self {
            syms: vec![],
            lens: vec![],
            codes: vec![],
        };
        for &(l, s) in &v {
            if prev_len != 0 {
                code = (code + 1) << (l - prev_len);
            }
            prev_len = l;
            let rev = (code.reverse_bits() >> (32 - u32::from(l))) as u16;
            out.syms.push(s);
            out.lens.push(l);
            out.codes.push(rev);
        }
        out
    }
    fn write(&self, w: &mut BitWriter, idx: usize) -> u16 {
        let i = idx % self.syms.len();
        w.put(u32::from(self.lens[i]), u64::from(self.codes[i]));
        self.syms[i]
    }
    fn write_sym(&self, w: &mut BitWriter, sym: u16) -> bool {
        match self.syms.iter().position(|&s| s == sym) {
            Some(i) => {
                w.put(u32::from(self.lens[i]), u64::from(self.codes[i]));
                true
            }
            None => false,
        }
    }
}

/// Writes a prefix code definition over `alphabet` symbols; returns the code
/// the generator assumes (None if it deliberately wrote an invalid one).
fn write_code(w: &mut BitWriter, inp: &mut In<'_>, alphabet: u32, prefer: &[u16]) -> Option<Code> {
    let width = alphabet_bits(alphabet);
    let kind = inp.u8() % 8;
    if kind == 7 {
        return write_complex(w, inp, alphabet);
    }
    let nsym = u32::from(inp.u8() % 4) + 1;
    w.put(2, 1);
    w.put(2, u64::from(nsym - 1));
    let mut syms: Vec<u16> = Vec::new();
    for i in 0..nsym {
        let mut s = if let Some(&p) = prefer.get(i as usize).filter(|_| inp.u8() < 160) {
            u32::from(p)
        } else {
            inp.below(alphabet)
        };
        if inp.rare(3) {
            s = inp.below(1 << width); // possibly out of range
        }
        if inp.rare(3) && i > 0 {
            s = u32::from(syms[0]); // duplicate
        }
        w.put(width, u64::from(s));
        syms.push(s as u16);
    }
    let lens: &[u8] = match nsym {
        1 => return Some(Code::single(syms[0])),
        2 => &[1, 1],
        3 => &[1, 2, 2],
        _ => {
            let select = inp.u8() & 1 == 1;
            w.put(1, u64::from(select));
            if select { &[1, 2, 3, 3] } else { &[2, 2, 2, 2] }
        }
    };
    let pairs: Vec<(u16, u8)> = syms.iter().copied().zip(lens.iter().copied()).collect();
    Some(Code::from_lengths(&pairs))
}

/// Complex code: fixed code length code (14 symbols of length 4, 4 of length 5),
/// then fuzzer-chosen code length symbols, simulated per RFC 7932 section 3.5.
fn write_complex(w: &mut BitWriter, inp: &mut In<'_>, alphabet: u32) -> Option<Code> {
    const ORDER: [usize; 18] = [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    // Code length code lengths indexed by symbol: 5 for symbols 14,15,16,17? pick 4 longest.
    let mut cl = [4u8; 18];
    for s in [13usize, 14, 15, 12] {
        cl[s] = 5;
    }
    // Fixed code for code length code lengths: value -> (bits, nbits)
    let enc = |v: u8| -> (u64, u32) {
        match v {
            0 => (0, 2),
            1 => (7, 4),
            2 => (3, 3),
            3 => (2, 2),
            4 => (1, 2),
            _ => (15, 4),
        }
    };
    w.put(2, 0); // HSKIP 0
    for &s in &ORDER {
        let (b, n) = enc(cl[s]);
        w.put(n, b);
    }
    let pairs: Vec<(u16, u8)> = (0..18u16).map(|s| (s, cl[usize::from(s)])).collect();
    let clc = Code::from_lengths(&pairs);
    // Generate tokens until the simulated space is exhausted.
    let mut lengths = vec![0u8; alphabet as usize];
    let mut symbol = 0usize;
    let mut space: i64 = 32768;
    let mut prev = 8u8;
    let mut repeat = 0u64;
    let mut repeat_len = 0u8;
    let mut steps = 0;
    while symbol < lengths.len() && space > 0 && steps < 2000 {
        steps += 1;
        let pick = inp.u8();
        let tok: u8 = if pick < 40 {
            16
        } else if pick < 70 {
            17
        } else if pick < 90 {
            0
        } else {
            1 + pick % 15
        };
        clc.write_sym(w, u16::from(tok));
        if tok < 16 {
            repeat = 0;
            if tok != 0 {
                lengths[symbol] = tok;
                prev = tok;
                space -= 32768 >> tok;
            }
            symbol += 1;
        } else {
            let (eb, newl) = if tok == 16 { (2u32, prev) } else { (3u32, 0u8) };
            let extra = inp.bits(eb);
            w.put(eb, extra);
            if repeat_len != newl {
                repeat = 0;
                repeat_len = newl;
            }
            let old = repeat;
            if repeat > 0 {
                repeat = (repeat - 2) << eb;
            }
            repeat += extra + 3;
            let delta = (repeat - old) as usize;
            if symbol + delta > lengths.len() {
                return None;
            }
            for l in &mut lengths[symbol..symbol + delta] {
                *l = newl;
            }
            symbol += delta;
            if newl != 0 {
                space -= (delta as i64) << (15 - newl);
            }
        }
    }
    if space != 0 {
        return None;
    }
    let pairs: Vec<(u16, u8)> = lengths
        .iter()
        .enumerate()
        .filter(|&(_, &l)| l != 0)
        .map(|(s, &l)| (s as u16, l))
        .collect();
    Some(Code::from_lengths(&pairs))
}

fn write_var_u8(w: &mut BitWriter, v: u32) {
    if v == 0 {
        w.put(1, 0);
    } else {
        let n = 31 - v.leading_zeros();
        w.put(1, 1);
        w.put(3, u64::from(n));
        w.put(n, u64::from(v - (1 << n)));
    }
}

/// Per-category block switching state, as the decoder sees it.
struct Cat {
    n: u32,
    types: Option<Code>,
    counts: Option<Code>,
    left: u32,
}

fn write_count(w: &mut BitWriter, inp: &mut In<'_>, counts: &Code) -> u32 {
    let sym = counts.write(w, usize::from(inp.u8()));
    let Some(r) = BLOCK_LENGTH.get(usize::from(sym)) else {
        return 1;
    };
    let extra = if inp.rare(200) {
        0
    } else {
        inp.bits(r.extra_bits) as u32
    };
    w.put(r.extra_bits, u64::from(extra));
    r.base + extra
}

fn header_cat(w: &mut BitWriter, inp: &mut In<'_>) -> Option<Cat> {
    let n = match inp.u8() {
        0..=150 => 1,
        151..=230 => 2 + u32::from(inp.u8() % 3),
        231..=250 => 1 + u32::from(inp.u8()),
        _ => 256,
    };
    write_var_u8(w, n - 1);
    if n == 1 {
        return Some(Cat {
            n,
            types: None,
            counts: None,
            left: 1 << 24,
        });
    }
    let types = write_code(w, inp, n + 2, &[0, 1, 2, 3])?;
    let counts = write_code(w, inp, 26, &[0, 1, 2])?;
    let left = write_count(w, inp, &counts);
    Some(Cat {
        n,
        types: Some(types),
        counts: Some(counts),
        left,
    })
}

/// Called before each symbol of a category; emits a block switch if due.
fn tick(w: &mut BitWriter, inp: &mut In<'_>, c: &mut Cat) {
    if c.left == 0 {
        if let (Some(t), Some(cn)) = (&c.types, &c.counts) {
            t.write(w, usize::from(inp.u8()));
            let cn = cn.clone();
            c.left = write_count(w, inp, &cn);
        }
    }
    c.left = c.left.saturating_sub(1);
}

fn write_context_map(w: &mut BitWriter, inp: &mut In<'_>, size: u32) -> Option<u32> {
    let ntrees = match inp.u8() {
        0..=150 => 1,
        151..=240 => 2 + u32::from(inp.u8() % 4),
        _ => 1 + u32::from(inp.u8()),
    };
    write_var_u8(w, ntrees - 1);
    if ntrees == 1 {
        return Some(1);
    }
    let rle = if inp.u8() & 1 == 1 {
        1 + u32::from(inp.u8() % 16)
    } else {
        0
    };
    if rle == 0 {
        w.put(1, 0);
    } else {
        w.put(1, 1);
        w.put(4, u64::from(rle - 1));
    }
    let code = write_code(w, inp, ntrees + rle, &[0, 1, 2])?;
    let mut i = 0u32;
    while i < size {
        let sym = u32::from(code.write(w, usize::from(inp.u8())));
        if sym != 0 && sym <= rle {
            let extra = inp.bits(sym) as u32;
            w.put(sym, u64::from(extra));
            i += (1 << sym) + extra;
        } else {
            i += 1;
        }
        if inp.done() && inp.rare(255) {
            break;
        }
    }
    w.put(1, u64::from(inp.u8() & 1));
    Some(ntrees)
}

struct St {
    pos: u64,
    max_backward: u64,
    cache: DistanceCache,
}

fn compressed_body(w: &mut BitWriter, inp: &mut In<'_>, st: &mut St, mlen: u32) -> Option<()> {
    let mut lit = header_cat(w, inp)?;
    let mut cmd = header_cat(w, inp)?;
    let mut dist = header_cat(w, inp)?;
    let npostfix = u32::from(inp.u8() % 4);
    let ndirect_f = u32::from(inp.u8() % 16);
    w.put(2, u64::from(npostfix));
    w.put(4, u64::from(ndirect_f));
    let ndirect = ndirect_f << npostfix;
    for _ in 0..lit.n {
        w.put(2, u64::from(inp.u8() & 3));
    }
    let lit_trees = write_context_map(w, inp, 64 * lit.n)?;
    let dist_trees = write_context_map(w, inp, 4 * dist.n)?;
    let dist_alphabet = 16 + ndirect + (48 << npostfix);
    // Identical codes for all trees of a kind, so tree selection does not matter.
    let lit_code = write_code(w, inp, 256, &[b'a'.into(), b'b'.into(), 0, 255])?;
    for _ in 1..lit_trees {
        if inp.rare(8) {
            write_code(w, inp, 256, &[])?;
            return Some(()); // trees differ; stop generating data meaningfully
        }
        // Re-emit the same simple code by replaying: simplest is a single-symbol code.
        replay(w, &lit_code, 256);
    }
    let cmd_code = write_code(w, inp, 704, &[130, 2, 140, 300, 10, 129])?;
    for _ in 1..cmd.n {
        replay(w, &cmd_code, 704);
    }
    let dist_code = write_code(w, inp, dist_alphabet, &[0, 1, 16, 20, 4, 10, 40])?;
    for _ in 1..dist_trees {
        replay(w, &dist_code, dist_alphabet);
    }
    let mut remaining = i64::from(mlen);
    let mut guard = 0;
    while remaining > 0 && guard < 400 && !inp.done() {
        guard += 1;
        tick(w, inp, &mut cmd);
        let sym = cmd_code.write(w, usize::from(inp.u8()));
        let Some(cc) = split_command(u32::from(sym)) else {
            return Some(());
        };
        let ir = INSERT_LENGTH[cc.insert_code as usize];
        let cr = COPY_LENGTH[cc.copy_code as usize];
        let ie = if inp.rare(220) {
            0
        } else {
            inp.bits(ir.extra_bits) as u32
        };
        let ce = if inp.rare(200) {
            0
        } else {
            inp.bits(cr.extra_bits) as u32
        };
        w.put(ir.extra_bits, u64::from(ie));
        w.put(cr.extra_bits, u64::from(ce));
        let insert = ir.base + ie;
        let copy = cr.base + ce;
        for _ in 0..insert.min(5000) {
            tick(w, inp, &mut lit);
            lit_code.write(w, usize::from(inp.u8()));
        }
        if insert > 5000 {
            return Some(());
        }
        st.pos += u64::from(insert);
        remaining -= i64::from(insert);
        if remaining <= 0 {
            break;
        }
        let mut short_zero = cc.implicit_distance;
        let distance: i64 = if cc.implicit_distance {
            i64::from(st.cache.0[0])
        } else {
            tick(w, inp, &mut dist);
            let ds = u32::from(dist_code.write(w, usize::from(inp.u8())));
            if ds < 16 {
                short_zero = ds == 0;
                st.cache.resolve(ds as u8).map_or(-1, i64::from)
            } else if ds < 16 + ndirect {
                i64::from(ds - 15)
            } else {
                let p = npostfix;
                let x = ds - 16 - ndirect;
                let nbits = 1 + (x >> (p + 1));
                if ds >= dist_alphabet || nbits > 24 {
                    return Some(());
                }
                let hcode = x >> p;
                let lcode = x & ((1 << p) - 1);
                let offset = ((2 + (hcode & 1)) << nbits) - 4;
                let extra = inp.bits(nbits) as u32;
                w.put(nbits, u64::from(extra));
                i64::from(((offset + extra) << p) + lcode + ndirect + 1)
            }
        };
        let max_distance = st.pos.min(st.max_backward) as i64;
        let produced: i64 = if distance > max_distance || distance <= 0 {
            if distance <= 0 {
                return Some(());
            }
            let off = (distance - max_distance - 1) as u32;
            let Some(bits) = krapfli::dictionary::size_bits(copy) else {
                return Some(());
            };
            match krapfli::transform::transformed_len(copy as usize, off >> bits) {
                Some(n) => n as i64,
                None => return Some(()),
            }
        } else {
            if !short_zero {
                st.cache.push(distance as u32);
            }
            i64::from(copy)
        };
        st.pos += produced as u64;
        remaining -= produced;
    }
    Some(())
}

/// Writes a copy of `code` as a definition (simple form when possible).
fn replay(w: &mut BitWriter, code: &Code, alphabet: u32) {
    let width = alphabet_bits(alphabet);
    if code.syms.len() <= 4 {
        let n = code.syms.len();
        w.put(2, 1);
        w.put(2, (n - 1) as u64);
        for &s in &code.syms {
            w.put(width, u64::from(s));
        }
        if n == 4 {
            w.put(1, u64::from(code.lens.contains(&3)));
        }
    } else {
        // Fall back to a one-symbol code (trees then differ, which is fine).
        w.put(2, 1);
        w.put(2, 0);
        w.put(width, u64::from(code.syms[0]));
    }
}

fn generate(inp: &mut In<'_>) -> Vec<u8> {
    let mut w = BitWriter::new();
    // Window bits.
    let wb: u64 = match inp.u8() % 8 {
        0 => {
            w.put(1, 0);
            16
        }
        1..=5 => {
            let n = u64::from(inp.u8() % 7) + 1;
            w.put(1, 1);
            w.put(3, n);
            17 + n
        }
        _ => {
            let m = u64::from(inp.u8() % 8);
            w.put(1, 1);
            w.put(3, 0);
            w.put(3, m);
            if m == 0 { 17 } else { 8 + m }
        }
    };
    let mut st = St {
        pos: 0,
        max_backward: (1u64 << wb.clamp(10, 24)) - 16,
        cache: DistanceCache::default(),
    };
    for _ in 0..1 + inp.u8() % 4 {
        let kind = inp.u8() % 8;
        if kind == 0 {
            w.put(2, 0b11); // ISLAST, ISLASTEMPTY
            break;
        }
        let is_last = inp.u8() % 3 == 0;
        w.put(1, u64::from(is_last));
        if is_last {
            w.put(1, 0);
        }
        if kind == 1 {
            // Metadata.
            w.put(2, 3);
            w.put(1, u64::from(inp.rare(5)));
            let nb = u64::from(inp.u8() % 4);
            w.put(2, nb);
            let mut len = 0u64;
            for i in 0..nb {
                let b = u64::from(inp.u8());
                w.put(8, b);
                len |= b << (8 * i);
            }
            let len = if nb == 0 { 0 } else { (len + 1).min(64) };
            if inp.rare(5) {
                w.put(1, 1);
            }
            w.pad_to_byte();
            for _ in 0..len {
                w.put(8, u64::from(inp.u8()));
            }
            if is_last {
                break;
            }
            continue;
        }
        let nib = u32::from(inp.u8() % 3);
        let mut mlen_m1 = match inp.u8() % 4 {
            0 => u32::from(inp.u8() % 8),
            1 => u32::from(inp.u8()),
            2 => inp.bits(16) as u32,
            _ => inp.bits(24) as u32,
        };
        mlen_m1 &= (1u32 << (4 * (nib + 4))) - 1;
        w.put(2, u64::from(nib));
        w.put(4 * (nib + 4), u64::from(mlen_m1));
        let mlen = mlen_m1 + 1;
        if !is_last {
            let unc = kind == 2;
            w.put(1, u64::from(unc));
            if unc {
                if inp.rare(5) {
                    w.put(1, 1);
                }
                w.pad_to_byte();
                for _ in 0..mlen.min(300) {
                    w.put(8, u64::from(inp.u8()));
                }
                st.pos += u64::from(mlen);
                continue;
            }
        }
        if compressed_body(&mut w, inp, &mut st, mlen).is_none() {
            break;
        }
        if is_last {
            break;
        }
    }
    if inp.rare(30) {
        w.put(2, 0b11);
    }
    let mut out = w.finish();
    if inp.rare(10) {
        out.push(inp.u8());
    }
    if inp.rare(10) {
        out.pop();
    }
    out
}

fuzz_target!(|data: &[u8]| {
    let mut inp = In(data);
    let stream = generate(&mut inp);
    let limits = Limits {
        max_output_bytes: CAP,
        max_memory_bytes: 1 << 28,
    };
    let mine = krapfli::decode(&stream, &limits);
    let theirs = ref_decode(&stream, CAP);
    match (&mine, &theirs) {
        (Err(Error::OutputLimit | Error::MemoryLimit), _) | (_, RefResult::TooBig) => {}
        (Ok(a), RefResult::Ok(b)) => assert!(a == b, "outputs differ"),
        (Err(_), RefResult::Err(_)) => {}
        (Ok(_), RefResult::Err(code)) => panic!("krapfli accepts, reference rejects with {code}"),
        (Err(e), RefResult::Ok(_)) => panic!("krapfli rejects with {e:?}, reference accepts"),
    }
});

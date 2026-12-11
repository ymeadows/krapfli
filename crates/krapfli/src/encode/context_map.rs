//! Context map encoding (RFC 7932 section 7.3): every run-length limit and
//! both move-to-front settings are tried, and the cheapest is kept.

use crate::bit_writer::BitSink;
use crate::encode::code_table::CodeTable;
use crate::prefix::{MAX_CODE_LEN, optimal_code};

/// Largest `RLEMAX` the format allows.
const MAX_RLE: u32 = 16;

/// A chosen context map encoding (for maps with two or more trees).
#[derive(Debug, Clone)]
pub(crate) struct ContextMapEncoding {
    rle_max: u32,
    imtf: bool,
    /// Symbols with run-length extra bits (`(symbol, extra)`).
    symbols: Vec<(u16, u32)>,
    code: CodeTable,
    bits: u64,
}

impl ContextMapEncoding {
    /// Bits of the encoding, excluding the `NTREES` field.
    #[cfg(test)]
    pub(crate) fn bits(&self) -> u64 {
        self.bits
    }
}

/// Forward move-to-front transform.
pub(crate) fn move_to_front(values: &[u8]) -> Vec<u8> {
    let mut mtf: [u8; 256] = core::array::from_fn(|i| u8::try_from(i).unwrap_or(0));
    let mut out = Vec::with_capacity(values.len());
    for &v in values {
        let index = mtf.iter().position(|&x| x == v).unwrap_or(0);
        out.push(u8::try_from(index).unwrap_or(0));
        if let Some(prefix) = mtf.get_mut(..=index) {
            prefix.rotate_right(1);
        }
    }
    out
}

/// Tokenizes `values` with zero runs up to code `rle_max`.
fn tokenize(values: &[u8], rle_max: u32) -> Vec<(u16, u32)> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some(&v) = values.get(i) {
        if v != 0 {
            let sym = u32::from(v).saturating_add(rle_max);
            out.push((u16::try_from(sym).unwrap_or(0), 0));
            i = i.saturating_add(1);
            continue;
        }
        let run = values
            .get(i..)
            .map_or(0, |r| r.iter().take_while(|&&x| x == 0).count());
        push_zero_run(&mut out, u32::try_from(run).unwrap_or(u32::MAX), rle_max);
        i = i.saturating_add(run);
    }
    out
}

fn push_zero_run(out: &mut Vec<(u16, u32)>, mut run: u32, rle_max: u32) {
    if rle_max == 0 {
        out.extend(core::iter::repeat_n(
            (0, 0),
            usize::try_from(run).unwrap_or(0),
        ));
        return;
    }
    let longest = 2u32.wrapping_shl(rle_max).saturating_sub(1);
    while run >= longest.saturating_add(1) {
        out.push((
            u16::try_from(rle_max).unwrap_or(0),
            1u32.wrapping_shl(rle_max).saturating_sub(1),
        ));
        run = run.saturating_sub(longest);
    }
    if run > 0 {
        let prefix = 31u32.saturating_sub(run.leading_zeros());
        let extra = run.saturating_sub(1u32.wrapping_shl(prefix));
        out.push((u16::try_from(prefix).unwrap_or(0), extra));
    }
}

/// Encodes one variant and measures it.
fn variant(values: &[u8], num_trees: u32, rle_max: u32, imtf: bool) -> Option<ContextMapEncoding> {
    let symbols = tokenize(values, rle_max);
    let alphabet = num_trees.saturating_add(rle_max);
    let mut histogram = vec![0u32; usize::try_from(alphabet).ok()?];
    let mut extra_bits = 0u64;
    for &(sym, _) in &symbols {
        let slot = histogram.get_mut(usize::from(sym))?;
        *slot = slot.saturating_add(1);
        if sym != 0 && u32::from(sym) <= rle_max {
            extra_bits = extra_bits.saturating_add(u64::from(sym));
        }
    }
    let code = CodeTable::new(optimal_code(&histogram, MAX_CODE_LEN)?, alphabet);
    let data = code.data_bits(&histogram)?;
    let header = if rle_max == 0 { 1u64 } else { 5 };
    let bits = header
        .saturating_add(code.encoding_bits())
        .saturating_add(data)
        .saturating_add(extra_bits)
        .saturating_add(1);
    Some(ContextMapEncoding {
        rle_max,
        imtf,
        symbols,
        code,
        bits,
    })
}

/// Chooses the cheapest encoding of `map` for `num_trees >= 2` trees.
pub(crate) fn encode_context_map(map: &[u8], num_trees: u32) -> Option<ContextMapEncoding> {
    let mtf = move_to_front(map);
    let mut best: Option<ContextMapEncoding> = None;
    for (values, imtf) in [(map, false), (mtf.as_slice(), true)] {
        let longest_run = longest_zero_run(values);
        let useful = 31u32
            .saturating_sub(longest_run.max(1).leading_zeros())
            .min(MAX_RLE);
        for rle_max in 0..=useful {
            let Some(candidate) = variant(values, num_trees, rle_max, imtf) else {
                continue;
            };
            if best.as_ref().is_none_or(|b| candidate.bits < b.bits) {
                best = Some(candidate);
            }
        }
    }
    best
}

fn longest_zero_run(values: &[u8]) -> u32 {
    let mut best = 0u32;
    let mut cur = 0u32;
    for &v in values {
        cur = if v == 0 { cur.saturating_add(1) } else { 0 };
        best = best.max(cur);
    }
    best
}

/// Writes an encoded context map (after the `NTREES` field).
pub(crate) fn write_context_map<S: BitSink>(sink: &mut S, enc: &ContextMapEncoding) {
    if enc.rle_max == 0 {
        sink.put(1, 0);
    } else {
        sink.put(1, 1);
        sink.put(4, u64::from(enc.rle_max.saturating_sub(1)));
    }
    enc.code.write_definition(sink);
    for &(sym, extra) in &enc.symbols {
        enc.code.write_symbol(sink, usize::from(sym));
        if sym != 0 && u32::from(sym) <= enc.rle_max {
            sink.put(u32::from(sym), u64::from(extra));
        }
    }
    sink.put(1, u64::from(enc.imtf));
}

/// Allows tests to inspect a code.
#[cfg(test)]
pub(crate) fn code_of(enc: &ContextMapEncoding) -> &crate::ir::PrefixCode {
    enc.code.code()
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
mod tests {
    use super::*;
    use crate::bit_reader::BitReader;
    use crate::bit_writer::{BitCounter, BitWriter};
    use crate::error::Budget;
    use crate::parse::header::read_context_map;

    fn round_trip(map: &[u8]) {
        let trees = u32::from(*map.iter().max().unwrap()) + 1;
        let enc = encode_context_map(map, trees).unwrap();
        let _ = code_of(&enc);
        let mut w = BitWriter::new();
        // NTREES field, as the meta-block writer emits it.
        crate::encode::write::write_var_len_u8(&mut w, trees - 1);
        let ntrees_bits = w.bit_len();
        write_context_map(&mut w, &enc);
        assert_eq!(w.bit_len() - ntrees_bits, enc.bits());
        let mut c = BitCounter::new(0);
        write_context_map(&mut c, &enc);
        assert_eq!(c.bit_len(), enc.bits());
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes);
        let (back, n) = read_context_map(&mut r, map.len(), &mut Budget::new(usize::MAX)).unwrap();
        assert_eq!(n, trees);
        assert_eq!(back, map);
    }

    #[test]
    fn maps_round_trip() {
        round_trip(&[0, 1]);
        round_trip(&[1, 1, 1, 0, 0, 0, 0, 0, 0, 2, 2, 2]);
        let mut big = vec![0u8; 64 * 256];
        for (i, v) in big.iter_mut().enumerate() {
            *v = if i % 97 == 0 { (i % 255) as u8 } else { 0 };
        }
        round_trip(&big);
        let ramp: Vec<u8> = (0..=255u8).cycle().take(1024).collect();
        round_trip(&ramp);
        let mut sparse = vec![0u8; 4000];
        sparse[3999] = 1;
        round_trip(&sparse);
    }

    #[test]
    fn mtf() {
        assert_eq!(move_to_front(&[1, 0, 0, 2]), vec![1, 1, 0, 2]);
    }

    #[test]
    fn zero_runs() {
        let t = tokenize(&[0; 40], 2);
        // Runs of up to 7 with RLEMAX 2: 7 * 5 + 5.
        assert_eq!(t.len(), 6);
        assert_eq!(tokenize(&[0, 3], 0), vec![(0, 0), (3, 0)]);
        assert_eq!(tokenize(&[0, 3], 1), vec![(0, 0), (4, 0)]);
        assert_eq!(longest_zero_run(&[0, 0, 1, 0]), 2);
    }
}

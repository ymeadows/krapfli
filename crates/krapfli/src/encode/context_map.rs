//! Context map encoding (RFC 7932 section 7.3): every run-length limit and
//! both move-to-front settings are tried, and the cheapest is kept.

use crate::bit_writer::BitSink;
use crate::checked;
use crate::encode::code_table::CodeTable;
use crate::error::Error;
use crate::prefix::optimize::search_code;
use crate::prefix::{CodeEffort, MAX_CODE_LEN, optimal_code};

mod relabel;
mod runs;

/// Largest `RLEMAX` the format allows.
const MAX_RLE: u32 = 16;
/// Parse-and-rebuild rounds when zero runs are chosen by cost.
const MAP_ROUNDS: usize = 4;
/// Best variants refined with the code length search.
const SEARCHED_VARIANTS: usize = 2;

/// A chosen context map encoding (for maps with two or more trees).
#[derive(Debug, Clone)]
pub(crate) struct ContextMapEncoding {
    rle_max: u32,
    imtf: bool,
    /// Symbols with run-length extra bits (`(symbol, extra)`).
    symbols: Vec<(u16, u32)>,
    code: CodeTable,
    bits: u64,
    /// Tree written at each position (empty: trees in their own order).
    order: Vec<usize>,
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
    let mut out = checked::with_capacity(values.len());
    for &v in values {
        let index = mtf.iter().position(|&x| x == v).unwrap_or(0);
        out.push(u8::try_from(index).unwrap_or(0));
        checked::move_to_front(&mut mtf, index);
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

/// Histogram of `symbols` over `alphabet` and their run-length extra bits.
fn symbol_histogram(
    symbols: &[(u16, u32)],
    alphabet: u32,
    rle_max: u32,
) -> Option<(Vec<u32>, u64)> {
    let mut histogram = checked::filled(usize::try_from(alphabet).ok()?, 0u32)?;
    let mut extra_bits = 0u64;
    for &(sym, _) in symbols {
        let slot = histogram.get_mut(usize::from(sym))?;
        *slot = slot.saturating_add(1);
        if sym != 0 && u32::from(sym) <= rle_max {
            extra_bits = extra_bits.saturating_add(u64::from(sym));
        }
    }
    Some((histogram, extra_bits))
}

/// The code for a context map symbol histogram at `effort`.
fn symbol_code(histogram: &[u32], alphabet: u32, effort: CodeEffort) -> Option<CodeTable> {
    let code = match effort {
        CodeEffort::Search => search_code(histogram, alphabet)?,
        _ => optimal_code(histogram, MAX_CODE_LEN)?,
    };
    Some(CodeTable::with_effort(code, alphabet, effort))
}

/// Measures `symbols` coded with a code built at `effort`.
fn measured(
    symbols: Vec<(u16, u32)>,
    shape: (u32, u32, bool),
    effort: CodeEffort,
) -> Option<ContextMapEncoding> {
    let (num_trees, rle_max, imtf) = shape;
    let alphabet = num_trees.saturating_add(rle_max);
    let (histogram, extra_bits) = symbol_histogram(&symbols, alphabet, rle_max)?;
    let code = symbol_code(&histogram, alphabet, effort)?;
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
        order: Vec::new(),
    })
}

/// Encodes one variant and measures it.
fn variant(values: &[u8], num_trees: u32, rle_max: u32, imtf: bool) -> Option<ContextMapEncoding> {
    let symbols = tokenize(values, rle_max);
    measured(symbols, (num_trees, rle_max, imtf), CodeEffort::Fast)
}

/// Re-tokenizes zero runs optimally under the costs of `start`'s code and
/// rebuilds the code at `effort`, while the total shrinks.
fn refine(values: &[u8], start: ContextMapEncoding, effort: CodeEffort) -> ContextMapEncoding {
    let num_trees = start.code.alphabet().saturating_sub(start.rle_max);
    let shape = (num_trees, start.rle_max, start.imtf);
    let mut best = start;
    if let Some(again) = measured(best.symbols.clone(), shape, effort)
        && again.bits < best.bits
    {
        best = again;
    }
    for _ in 0..MAP_ROUNDS {
        let costs = best.code.symbol_costs();
        let Some(symbols) = runs::optimal_tokens(values, best.rle_max, &costs) else {
            break;
        };
        match measured(symbols, shape, effort) {
            Some(c) if c.bits < best.bits => best = c,
            _ => break,
        }
    }
    best
}

/// Chooses the cheapest encoding of `map` for `num_trees >= 2` trees; with
/// [`CodeEffort::Search`] the trees may also be renumbered.
pub(crate) fn encode_context_map(
    map: &[u8],
    num_trees: u32,
    effort: CodeEffort,
) -> Option<ContextMapEncoding> {
    let mut best = encode_values(map, num_trees, effort)?;
    if effort != CodeEffort::Search {
        return Some(best);
    }
    let trees = usize::try_from(num_trees).ok()?;
    let mut quick: Option<(ContextMapEncoding, Vec<u8>)> = None;
    let Some(orders) = relabel::candidate_orders(map, trees) else {
        return Some(best);
    };
    for order in orders {
        let values = relabel::relabel(map, &order)?;
        let Some(mut enc) = encode_values(&values, num_trees, CodeEffort::Exact) else {
            continue;
        };
        enc.order = order;
        if quick.as_ref().is_none_or(|(q, _)| enc.bits < q.bits) {
            quick = Some((enc, values));
        }
    }
    if let Some((enc, values)) = quick {
        let order = enc.order.clone();
        let candidate =
            encode_values(&values, num_trees, CodeEffort::Search).map_or(enc, |mut c| {
                c.order = order;
                c
            });
        if candidate.bits < best.bits {
            best = candidate;
        }
    }
    Some(best)
}

/// The tree written at each position: `order[i]` is the tree of number `i`.
pub(crate) fn tree_order(enc: Option<&ContextMapEncoding>, num_trees: usize) -> Vec<usize> {
    match enc {
        Some(e) if !e.order.is_empty() => e.order.clone(),
        _ => (0..num_trees).collect(),
    }
}

/// Chooses the cheapest encoding of the values `map` (no renumbering).
fn encode_values(map: &[u8], num_trees: u32, effort: CodeEffort) -> Option<ContextMapEncoding> {
    let mtf = move_to_front(map);
    let mut best: Option<ContextMapEncoding> = None;
    let mut refined: Vec<ContextMapEncoding> = Vec::new();
    for (values, imtf) in [(map, false), (mtf.as_slice(), true)] {
        let longest_run = longest_zero_run(values);
        let useful = 31u32
            .saturating_sub(longest_run.max(1).leading_zeros())
            .min(MAX_RLE);
        let top = if effort == CodeEffort::Search {
            MAX_RLE
        } else {
            useful
        };
        for rle_max in 0..=top {
            let Some(mut candidate) = variant(values, num_trees, rle_max, imtf) else {
                continue;
            };
            if effort != CodeEffort::Fast {
                candidate = refine(values, candidate, CodeEffort::Exact);
            }
            if effort == CodeEffort::Search {
                refined.push(candidate.clone());
            }
            if best.as_ref().is_none_or(|b| candidate.bits < b.bits) {
                best = Some(candidate);
            }
        }
    }
    checked::sort_by_key(&mut refined, |c| c.bits);
    for c in refined.into_iter().take(SEARCHED_VARIANTS) {
        let values = if c.imtf { mtf.as_slice() } else { map };
        let candidate = refine(values, c, CodeEffort::Search);
        if best.as_ref().is_none_or(|b| candidate.bits < b.bits) {
            best = Some(candidate);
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
pub(crate) fn write_context_map<S: BitSink>(
    sink: &mut S,
    enc: &ContextMapEncoding,
) -> Result<(), Error> {
    if enc.rle_max == 0 {
        sink.put(1, 0);
    } else {
        sink.put(1, 1);
        sink.put(4, u64::from(enc.rle_max.saturating_sub(1)));
    }
    enc.code.write_definition(sink);
    for &(sym, extra) in &enc.symbols {
        enc.code.write_symbol(sink, usize::from(sym))?;
        if sym != 0 && u32::from(sym) <= enc.rle_max {
            sink.put(u32::from(sym), u64::from(extra));
        }
    }
    sink.put(1, u64::from(enc.imtf));
    Ok(())
}

/// Allows tests to inspect a code.
#[cfg(test)]
pub(crate) fn code_of(enc: &ContextMapEncoding) -> &crate::ir::PrefixCode {
    enc.code.code()
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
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
        let fast = round_trip_with(map, CodeEffort::Fast);
        let exact = round_trip_with(map, CodeEffort::Exact);
        let search = round_trip_with(map, CodeEffort::Search);
        assert!(exact <= fast && search <= exact, "{fast} {exact} {search}");
    }

    fn round_trip_with(map: &[u8], effort: CodeEffort) -> u64 {
        let trees = u32::from(*map.iter().max().unwrap()) + 1;
        let enc = encode_context_map(map, trees, effort).unwrap();
        let _ = code_of(&enc);
        let mut w = BitWriter::new();
        // NTREES field, as the meta-block writer emits it.
        crate::encode::write::write_var_len_u8(&mut w, trees - 1);
        let ntrees_bits = w.bit_len();
        write_context_map(&mut w, &enc).unwrap();
        assert_eq!(w.bit_len() - ntrees_bits, enc.bits());
        let mut c = BitCounter::new(0);
        write_context_map(&mut c, &enc).unwrap();
        assert_eq!(c.bit_len(), enc.bits());
        let bytes = w.finish();
        let mut r = BitReader::new(&bytes);
        let (back, n) = read_context_map(&mut r, map.len(), &mut Budget::new(usize::MAX)).unwrap();
        assert_eq!(n, trees);
        // Renumbered trees: value `i` read back means tree `order[i]`.
        let order = tree_order(Some(&enc), trees as usize);
        let mapped: Vec<u8> = back.iter().map(|&v| order[usize::from(v)] as u8).collect();
        assert_eq!(mapped, map);
        enc.bits()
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
        // Trees numbered against their first appearance and frequency.
        let shuffled: Vec<u8> = (0..640u32)
            .map(|i| [5u8, 5, 3, 0, 5, 1, 4, 2][(i / 9 % 8) as usize])
            .collect();
        round_trip(&shuffled);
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

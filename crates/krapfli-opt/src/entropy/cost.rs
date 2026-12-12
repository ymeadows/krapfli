//! Cost models: fast entropy estimates for inner loops and near-exact costs
//! (real optimal codes, real header encodings) for comparing candidates.

use super::invalid;
use crate::types::Error;
use krapfli::ir::PrefixCode;
use krapfli::prefix::{MAX_CODE_LEN, encoded_code_cost, optimal_code, smooth_for_rle, symbol_cost};
use krapfli::tables::{BLOCK_LENGTH, NUM_BLOCK_LENGTH_SYMBOLS, alphabet_bits, find_code};

/// `x` as `f64` (exact below 2^53).
pub(super) fn f64_of(x: u64) -> f64 {
    let hi = u32::try_from(x.wrapping_shr(32)).unwrap_or(u32::MAX);
    let lo = u32::try_from(x & 0xFFFF_FFFF).unwrap_or(0);
    f64::from(hi).mul_add(4_294_967_296.0, f64::from(lo))
}

/// `x` as `f64`.
pub(super) fn f64_of_usize(x: usize) -> f64 {
    f64_of(u64::try_from(x).unwrap_or(u64::MAX))
}

/// `n * log2(n)` (0 for 0).
fn nlog2n(n: u64) -> f64 {
    if n == 0 {
        return 0.0;
    }
    let f = f64_of(n);
    f * f.log2()
}

/// Shannon cost in bits of coding `hist` with its own statistics.
pub(super) fn entropy_bits(hist: &[u32]) -> f64 {
    let mut total = 0u64;
    let mut sum = 0.0;
    for &c in hist {
        total = total.saturating_add(u64::from(c));
        sum += nlog2n(u64::from(c));
    }
    (nlog2n(total) - sum).max(0.0)
}

/// Estimated bits of a zero run of `run` code lengths.
fn zero_run_bits(run: usize) -> f64 {
    if run < 3 {
        return 2.5 * f64_of_usize(run);
    }
    let log8 = f64_of_usize(run.saturating_sub(2)).log2() / 3.0;
    6.0 * log8.ceil().max(1.0)
}

/// Estimated bits of a prefix code definition for `hist` over an alphabet
/// of `hist.len()` symbols.
pub(super) fn header_estimate(hist: &[u32]) -> f64 {
    header_estimate_iter(hist.iter().copied(), hist.len())
}

/// [`header_estimate`] of the counts produced by `counts` (alphabet `len`).
pub(super) fn header_estimate_iter<I: Iterator<Item = u32> + Clone>(counts: I, len: usize) -> f64 {
    let width = f64::from(alphabet_bits(u32::try_from(len).unwrap_or(u32::MAX)));
    let used = counts.clone().filter(|&c| c != 0).count();
    if used <= 4 {
        return 4.0 + f64_of_usize(used.max(1)) * width + if used == 4 { 1.0 } else { 0.0 };
    }
    let mut bits = 16.0;
    let mut run = 0usize;
    for c in counts {
        if c == 0 {
            run = run.saturating_add(1);
            continue;
        }
        bits += zero_run_bits(run) + 3.0;
        run = 0;
    }
    bits
}

/// Fast estimate of a tree's total cost (definition plus data).
pub(super) fn tree_estimate(hist: &[u32]) -> f64 {
    let used = hist.iter().filter(|&&c| c != 0).count();
    if used == 0 {
        return 0.0;
    }
    let data = entropy_bits(hist);
    // Integer code lengths cost a little more than entropy.
    header_estimate(hist) + data * 1.003
}

/// Data bits of `hist` under `code`; `None` if a used symbol is not coded.
fn data_bits(hist: &[u32], code: &PrefixCode) -> Option<u64> {
    let mut bits = 0u64;
    for (s, &c) in hist.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let len = symbol_cost(code, s)?;
        bits = bits.saturating_add(u64::from(c).saturating_mul(u64::from(len)));
    }
    Some(bits)
}

/// Exact bits (definition plus data) of the tree the serializer builds for `hist`.
///
/// # Errors
/// [`Error::Core`] if `hist` is too large for a prefix code.
pub(super) fn tree_exact(hist: &[u32]) -> Result<u64, Error> {
    let alphabet = u32::try_from(hist.len()).map_err(|_| invalid("alphabet"))?;
    let total = |h: &[u32]| -> Result<u64, Error> {
        let code = optimal_code(h, MAX_CODE_LEN).ok_or(invalid("histogram"))?;
        let data = data_bits(hist, &code).ok_or(invalid("code"))?;
        Ok(data.saturating_add(encoded_code_cost(&code, alphabet)))
    };
    let mut best = total(hist)?;
    if let Some(smoothed) = smooth_for_rle(hist) {
        best = best.min(total(&smoothed)?);
    }
    Ok(best)
}

/// Bits of the variable-length code of section 9.2 for `value` (0..=255).
pub(super) fn var_len_bits(value: usize) -> u64 {
    if value == 0 {
        return 1;
    }
    let n = usize::BITS
        .saturating_sub(1)
        .saturating_sub(value.leading_zeros());
    4u64.saturating_add(u64::from(n))
}

/// Forward move-to-front transform.
fn move_to_front(values: &[u8]) -> Vec<u8> {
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

/// Adds the symbols of a zero run of `run` with `rle_max` to `hist`; returns extra bits.
fn zero_run_symbols(hist: &mut [u32], mut run: u32, rle_max: u32) -> u64 {
    let bump = |hist: &mut [u32], s: u32, by: u32| {
        if let Some(x) = usize::try_from(s).ok().and_then(|s| hist.get_mut(s)) {
            *x = x.saturating_add(by);
        }
    };
    if rle_max == 0 {
        bump(hist, 0, run);
        return 0;
    }
    let longest = 2u32.wrapping_shl(rle_max).saturating_sub(1);
    let mut extra = 0u64;
    while run > longest {
        bump(hist, rle_max, 1);
        extra = extra.saturating_add(u64::from(rle_max));
        run = run.saturating_sub(longest);
    }
    if run > 0 {
        let prefix = 31u32.saturating_sub(run.leading_zeros());
        bump(hist, prefix, 1);
        extra = extra.saturating_add(u64::from(prefix));
    }
    extra
}

/// Bits of one context map encoding variant.
fn map_variant(values: &[u8], trees: u32, rle_max: u32) -> Option<u64> {
    let alphabet = trees.saturating_add(rle_max);
    let mut hist = vec![0u32; usize::try_from(alphabet).ok()?];
    let mut extra = 0u64;
    let mut run = 0u32;
    for &v in values {
        if v == 0 {
            run = run.saturating_add(1);
            continue;
        }
        extra = extra.saturating_add(zero_run_symbols(&mut hist, run, rle_max));
        run = 0;
        let slot = hist.get_mut(usize::try_from(u32::from(v).saturating_add(rle_max)).ok()?)?;
        *slot = slot.saturating_add(1);
    }
    extra = extra.saturating_add(zero_run_symbols(&mut hist, run, rle_max));
    let code = optimal_code(&hist, MAX_CODE_LEN)?;
    let header = if rle_max == 0 { 1u64 } else { 5 };
    Some(
        header
            .saturating_add(encoded_code_cost(&code, alphabet))
            .saturating_add(data_bits(&hist, &code)?)
            .saturating_add(extra)
            .saturating_add(1),
    )
}

fn longest_zero_run(values: &[u8]) -> u32 {
    let (mut best, mut cur) = (0u32, 0u32);
    for &v in values {
        cur = if v == 0 { cur.saturating_add(1) } else { 0 };
        best = best.max(cur);
    }
    best
}

/// Exact bits of a context map with `trees` trees, including the `NTREES` field.
pub(super) fn context_map_bits(map: &[u8], trees: usize) -> u64 {
    let ntrees = var_len_bits(trees.saturating_sub(1));
    if trees < 2 {
        return ntrees;
    }
    let n = u32::try_from(trees).unwrap_or(256);
    let mtf = move_to_front(map);
    let mut best = u64::MAX;
    for values in [map, mtf.as_slice()] {
        let useful = 31u32
            .saturating_sub(longest_zero_run(values).max(1).leading_zeros())
            .min(16);
        for rle_max in 0..=useful {
            if let Some(bits) = map_variant(values, n, rle_max) {
                best = best.min(bits);
            }
        }
    }
    ntrees.saturating_add(best)
}

/// Near-exact bits of the block switch commands, block type codes, and the
/// `NBLTYPES` field of a split given as runs of (type, length).
pub(super) fn switch_bits(runs: &[(u8, u32)], num_types: usize) -> Result<u64, Error> {
    let header = var_len_bits(num_types.saturating_sub(1));
    if num_types < 2 {
        return Ok(header);
    }
    let n = u32::try_from(num_types).map_err(|_| invalid("types"))?;
    let mut types = vec![0u32; num_types.saturating_add(2)];
    let mut counts = vec![0u32; NUM_BLOCK_LENGTH_SYMBOLS];
    let mut extra = 0u64;
    let mut ring = [1u32, 0u32];
    for (i, &(t, len)) in runs.iter().enumerate() {
        let code = find_code(&BLOCK_LENGTH, len.max(1)).ok_or(invalid("block length"))?;
        bump(&mut counts, code);
        let range = BLOCK_LENGTH.get(code).ok_or(invalid("block length"))?;
        extra = extra.saturating_add(u64::from(range.extra_bits));
        if i == 0 {
            continue;
        }
        let t = u32::from(t);
        let sym = if ring[1].saturating_add(1).checked_rem(n) == Some(t) {
            1
        } else if ring[0] == t {
            0
        } else {
            t.saturating_add(2)
        };
        ring = [ring[1], t];
        bump(&mut types, usize::try_from(sym).unwrap_or(0));
    }
    let a = tree_exact(&types)?;
    let b = tree_exact(&counts)?;
    Ok(header
        .saturating_add(a)
        .saturating_add(b)
        .saturating_add(extra))
}

fn bump(hist: &mut [u32], s: usize) {
    if let Some(x) = hist.get_mut(s) {
        *x = x.saturating_add(1);
    }
}

/// Per-symbol cost table (`-log2 p`) of `hist`; unseen symbols cost
/// `log2(total) + 2` as in the reference block splitter.
pub(super) fn bit_table(hist: &[u32], out: &mut [f64]) {
    let total: u64 = hist.iter().map(|&c| u64::from(c)).sum();
    let log_total = if total == 0 {
        0.0
    } else {
        f64_of(total).log2()
    };
    for (o, &c) in out.iter_mut().zip(hist) {
        *o = if c == 0 {
            log_total + 2.0
        } else {
            log_total - f64::from(c).log2()
        };
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::float_cmp)]
mod tests {
    use super::*;

    #[test]
    fn basics() {
        assert_eq!(f64_of(1 << 40), 1_099_511_627_776.0);
        assert!((entropy_bits(&[1, 1, 2]) - 6.0).abs() < 1e-9);
        assert_eq!(var_len_bits(0), 1);
        assert_eq!(var_len_bits(1), 4);
        assert_eq!(var_len_bits(255), 11);
        assert_eq!(context_map_bits(&[0; 64], 1), 1);
        let mut t = [0.0; 3];
        bit_table(&[2, 2, 0], &mut t);
        assert_eq!(t, [1.0, 1.0, 4.0]);
    }

    #[test]
    fn tree_costs() {
        let mut h = vec![0u32; 256];
        h[3] = 10;
        // One-symbol code: 4 header bits plus an 8-bit symbol, no data bits.
        assert_eq!(tree_exact(&h).unwrap(), 12);
        h[4] = 10;
        assert_eq!(tree_exact(&h).unwrap(), 4 + 16 + 20);
        assert!(tree_estimate(&h) > 20.0);
    }

    #[test]
    fn switches() {
        assert_eq!(switch_bits(&[(0, 5)], 1).unwrap(), 1);
        assert!(switch_bits(&[(0, 5), (1, 7), (0, 3)], 2).unwrap() > 4);
    }
}

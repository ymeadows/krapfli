//! Fast kernels of the cost estimates: table-driven `n log2 n` and zero-run
//! costs, and the tree estimate of a (sum of) histograms visiting only used
//! symbols through occupancy bit masks.
//!
//! Every function returns exactly (bit for bit) what the plain formulas of
//! [`super::cost`] return: the tables hold values computed by the same
//! expressions, and sums run over the used symbols in the same order (unused
//! symbols add `+0.0`, which changes nothing).

use super::cost::{f64_of, f64_of_usize, zero_run_bits};
use crate::checked;
use crate::types::Error;
use krapfli::tables::alphabet_bits;
use std::sync::OnceLock;

/// Size of the `n * log2(n)` lookup table.
const XLOG_TABLE: usize = 1 << 16;

/// Size of the zero-run cost table (larger than every alphabet).
const RUN_TABLE: usize = 1 << 11;

fn xlog_table() -> &'static [f64] {
    static TABLE: OnceLock<Vec<f64>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..XLOG_TABLE)
            .map(|n| {
                let f = f64_of_usize(n);
                if n == 0 { 0.0 } else { f * f.log2() }
            })
            .collect()
    })
}

fn run_table() -> &'static [f64] {
    static TABLE: OnceLock<Vec<f64>> = OnceLock::new();
    TABLE.get_or_init(|| (0..RUN_TABLE).map(zero_run_bits).collect())
}

fn log2_table() -> &'static [f64] {
    static TABLE: OnceLock<Vec<f64>> = OnceLock::new();
    TABLE.get_or_init(|| (0..XLOG_TABLE).map(|n| f64_of_usize(n).log2()).collect())
}

/// `log2(x)` (as `f64_of(x).log2()`).
pub(super) fn log2(x: u64) -> f64 {
    if let Some(&v) = usize::try_from(x).ok().and_then(|i| log2_table().get(i)) {
        return v;
    }
    f64_of(x).log2()
}

/// `x * log2(x)` (0 for 0).
pub(super) fn xlog(x: u64) -> f64 {
    if let Some(&v) = usize::try_from(x).ok().and_then(|i| xlog_table().get(i)) {
        return v;
    }
    let f = f64_of(x);
    f * f.log2()
}

/// `x * log2(x)` of a count (0 for 0).
pub(super) fn xlog32(x: u32) -> f64 {
    xlog(u64::from(x))
}

/// Estimated bits of a zero run of `run` code lengths (as [`zero_run_bits`]).
fn zero_run(run: usize) -> f64 {
    run_table()
        .get(run)
        .copied()
        .unwrap_or_else(|| zero_run_bits(run))
}

/// Sparse rows: the used symbols and counts of each row of a dense matrix.
#[derive(Debug, Clone, Default)]
pub(super) struct Sparse {
    syms: Vec<u32>,
    counts: Vec<u32>,
    /// Row `r` is `starts[r]..starts[r + 1]`.
    starts: Vec<usize>,
}

impl Sparse {
    /// The sparse form of `rows` rows of `width` counts in `dense`.
    pub(super) fn of(dense: &[u32], width: usize) -> Self {
        let mut out = Self {
            starts: Vec::from([0]),
            ..Self::default()
        };
        for row in checked::chunks_exact(dense, width.max(1)) {
            let used = row.iter().enumerate().filter(|&(_, &c)| c != 0);
            for (s, &c) in used {
                out.syms.push(u32::try_from(s).unwrap_or(u32::MAX));
                out.counts.push(c);
            }
            out.starts.push(out.syms.len());
        }
        out
    }

    /// Symbols and counts of row `r`.
    pub(super) fn row(&self, r: usize) -> (&[u32], &[u32]) {
        let (a, b) = (
            self.starts.get(r).copied().unwrap_or(0),
            self.starts.get(r.saturating_add(1)).copied().unwrap_or(0),
        );
        (
            self.syms.get(a..b).unwrap_or(&[]),
            self.counts.get(a..b).unwrap_or(&[]),
        )
    }
}

/// `sum(count * table[sym])` over a sparse row, in order, or `None` as soon
/// as a partial sum reaches `limit`. The terms must not be negative, so the
/// partial sums never decrease and an abandoned sum would reach `limit` too.
pub(super) fn dot_below(syms: &[u32], counts: &[u32], table: &[f64], limit: f64) -> Option<f64> {
    let mut sum = 0.0f64;
    let pairs = checked::chunks(syms, 8).zip(checked::chunks(counts, 8));
    for (s8, c8) in pairs {
        for (&s, &c) in s8.iter().zip(c8) {
            let v = usize::try_from(s)
                .ok()
                .and_then(|s| table.get(s))
                .copied()
                .unwrap_or(0.0);
            sum += f64::from(c) * v;
        }
        if sum >= limit {
            return None;
        }
    }
    Some(sum)
}

/// Occupancy mask of `hist`: bit `s` is set when `hist[s] != 0`.
pub(super) fn mask_of(hist: &[u32]) -> Result<Vec<u64>, Error> {
    let mut out = checked::filled(checked::div_ceil(hist.len(), 64), 0u64)?;
    for (w, chunk) in out.iter_mut().zip(checked::chunks(hist, 64)) {
        for (bit, &c) in chunk.iter().enumerate() {
            if c != 0 {
                *w |= 1u64.wrapping_shl(u32::try_from(bit).unwrap_or(0));
            }
        }
    }
    Ok(out)
}

/// `dst |= src`, word by word.
pub(super) fn or_into(dst: &mut [u64], src: &[u64]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d |= s;
    }
}

/// Running sums of a tree estimate.
struct Acc {
    used: usize,
    total: u64,
    slog: f64,
    header: f64,
    next: usize,
}

impl Acc {
    const fn new() -> Self {
        Self {
            used: 0,
            total: 0,
            slog: 0.0,
            header: 16.0,
            next: 0,
        }
    }

    fn push(&mut self, s: usize, c: u32) {
        if c == 0 {
            return;
        }
        self.used = self.used.saturating_add(1);
        self.total = self.total.saturating_add(u64::from(c));
        self.slog += xlog32(c);
        self.header += zero_run(s.saturating_sub(self.next)) + 3.0;
        self.next = s.saturating_add(1);
    }

    /// The estimate for an alphabet of `len` symbols (as
    /// [`super::cost::tree_estimate`]).
    fn finish(&self, len: usize) -> f64 {
        if self.used == 0 {
            return 0.0;
        }
        let data = (xlog(self.total) - self.slog).max(0.0);
        let header = if self.used <= 4 {
            let width = f64::from(alphabet_bits(u32::try_from(len).unwrap_or(u32::MAX)));
            4.0 + f64_of_usize(self.used.max(1)) * width + if self.used == 4 { 1.0 } else { 0.0 }
        } else {
            self.header
        };
        header + data * 1.003
    }
}

/// Visits the set bits of `mask` in increasing order.
fn for_each_bit(mask: &[u64], mut f: impl FnMut(usize)) {
    for (w, &word) in mask.iter().enumerate() {
        let mut m = word;
        let base = w.saturating_mul(64);
        while m != 0 {
            let bit = usize::try_from(m.trailing_zeros()).unwrap_or(0);
            m &= m.wrapping_sub(1);
            f(base.saturating_add(bit));
        }
    }
}

/// [`super::cost::tree_estimate`] of `hist` whose occupancy mask is `mask`.
pub(super) fn estimate(hist: &[u32], mask: &[u64]) -> f64 {
    let mut acc = Acc::new();
    for_each_bit(mask, |s| acc.push(s, hist.get(s).copied().unwrap_or(0)));
    acc.finish(hist.len())
}

/// [`super::cost::tree_estimate`] of `a + b` (equal lengths) with occupancy
/// masks `ma` and `mb`.
pub(super) fn estimate_sum(left: &[u32], right: &[u32], lmask: &[u64], rmask: &[u64]) -> f64 {
    let mut acc = Acc::new();
    for (w, (&lw, &rw)) in lmask.iter().zip(rmask).enumerate() {
        let mut bits = lw | rw;
        let base = w.saturating_mul(64);
        while bits != 0 {
            let bit = usize::try_from(bits.trailing_zeros()).unwrap_or(0);
            bits &= bits.wrapping_sub(1);
            let sym = base.saturating_add(bit);
            let count = left
                .get(sym)
                .copied()
                .unwrap_or(0)
                .saturating_add(right.get(sym).copied().unwrap_or(0));
            acc.push(sym, count);
        }
    }
    acc.finish(left.len())
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
#[allow(
    clippy::float_cmp,
    clippy::indexing_slicing,
    clippy::excessive_nesting,
    clippy::arithmetic_side_effects
)]
mod tests {
    use super::*;
    use crate::entropy::cost::tree_estimate;

    fn lcg(seed: &mut u64) -> u32 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        u32::try_from(seed.wrapping_shr(33)).unwrap_or(0)
    }

    #[test]
    fn matches_plain_estimate() {
        let mut seed = 7u64;
        for len in [4usize, 26, 64, 256, 704, 1000] {
            for density in [1u32, 3, 10, 50, 100] {
                let mut gen_hist = || -> Vec<u32> {
                    (0..len)
                        .map(|_| {
                            if lcg(&mut seed) % 100 < density {
                                lcg(&mut seed) % 5000
                            } else {
                                0
                            }
                        })
                        .collect()
                };
                let a = gen_hist();
                let b = gen_hist();
                let (ma, mb) = (mask_of(&a).unwrap(), mask_of(&b).unwrap());
                assert_eq!(estimate(&a, &ma), tree_estimate(&a));
                let sum: Vec<u32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
                assert_eq!(estimate_sum(&a, &b, &ma, &mb), tree_estimate(&sum));
            }
        }
        assert_eq!(xlog(100_000), 100_000.0 * 100_000f64.log2());
        let mut visited = Vec::new();
        for_each_bit(&[0b101, 1], |s| visited.push(s));
        assert_eq!(visited, vec![0, 2, 64]);
    }

    #[test]
    fn zero_run_matches_the_formula_inside_and_beyond_the_table() {
        for run in [
            0,
            1,
            2,
            3,
            10,
            11,
            138,
            139,
            RUN_TABLE - 1,
            RUN_TABLE,
            RUN_TABLE + 1,
            5000,
        ] {
            assert_eq!(zero_run(run), zero_run_bits(run), "run {run}");
        }
    }
}

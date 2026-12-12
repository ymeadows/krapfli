//! Exact choice of the code length code (RFC 7932 section 3.5): a DP over
//! the fixed storage order with the Kraft sum as state finds the complete
//! code (lengths at most 5) minimizing its header bits plus token bits, for
//! every `HSKIP`; the one-symbol form is compared as well.

use crate::checked;
use crate::tables::{CODE_LENGTH_ORDER, NUM_CODE_LENGTH_SYMBOLS};

/// Bit counts of the fixed code for code length code lengths 0..=5.
pub(crate) const CL_CODE_LENS: [u8; 6] = [2, 4, 3, 2, 2, 4];

/// A code length code chosen for a token histogram.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClCode {
    /// Lengths as written in the header.
    pub(crate) lengths: [u8; NUM_CODE_LENGTH_SYMBOLS],
    /// Bits per token (all zero for a one-symbol code).
    pub(crate) bits: [u8; NUM_CODE_LENGTH_SYMBOLS],
    /// `HSKIP` value (0, 2, or 3).
    pub(crate) hskip: u8,
    /// Last order position written.
    pub(crate) last: u8,
    /// Header bits: the `HSKIP` field plus the written lengths.
    pub(crate) header_bits: u64,
    /// Token bits (without extra bits) under this code.
    pub(crate) data_bits: u64,
}

/// One DP cell: best cost and the length chosen to reach it.
#[derive(Debug, Clone, Copy)]
struct Cell {
    cost: u64,
    len: u8,
    from: u8,
}

const UNREACHED: Cell = Cell {
    cost: u64::MAX,
    len: 0,
    from: 0,
};

/// The code length code minimizing header plus token bits for `hist`, over
/// every complete code with lengths at most 5, every `HSKIP`, and the
/// one-symbol form. `None` if `hist` is empty.
pub(crate) fn best_cl_code(hist: &[u32; NUM_CODE_LENGTH_SYMBOLS]) -> Option<ClCode> {
    let used: Vec<usize> = (0..NUM_CODE_LENGTH_SYMBOLS)
        .filter(|&s| hist.get(s).is_some_and(|&h| h != 0))
        .collect();
    let mut best: Option<ClCode> = match used.as_slice() {
        [] => return None,
        [only] => single_cl_code(*only),
        _ => None,
    };
    for hskip in [0u8, 2, 3] {
        let skipped = CODE_LENGTH_ORDER.iter().take(usize::from(hskip));
        if skipped.copied().any(|s| used.contains(&s)) {
            continue;
        }
        if let Some(c) = complete_cl_code(hist, hskip)
            && best.is_none_or(|b| c.header_bits.saturating_add(c.data_bits) < total(&b))
        {
            best = Some(c);
        }
    }
    best
}

fn total(c: &ClCode) -> u64 {
    c.header_bits.saturating_add(c.data_bits)
}

/// The one-symbol code length code for symbol `only`.
fn single_cl_code(only: usize) -> Option<ClCode> {
    let pos = CODE_LENGTH_ORDER.iter().position(|&s| s == only)?;
    let hskip: u8 = if pos >= 3 {
        3
    } else if pos >= 2 {
        2
    } else {
        0
    };
    let mut lengths = [0u8; NUM_CODE_LENGTH_SYMBOLS];
    *lengths.get_mut(only)? = 3;
    let written = 18u64.saturating_sub(u64::from(hskip));
    Some(ClCode {
        lengths,
        bits: [0; NUM_CODE_LENGTH_SYMBOLS],
        hskip,
        last: 17,
        header_bits: 2u64.saturating_add(written.saturating_mul(2)),
        data_bits: 0,
    })
}

/// One order position of the code length code DP.
struct Position {
    p: usize,
    /// Tokens of this position's symbol.
    count: u64,
    /// No later position's symbol is used.
    rest_unused: bool,
}

/// DP over order positions: `cells[p][s]` is the best cost after deciding
/// positions before `p` with Kraft sum `s` (in units of 1/32).
struct ClDp {
    cells: Vec<[Cell; 33]>,
    /// Best complete code: cost and its last written position.
    best: Option<(u64, usize)>,
}

impl ClDp {
    /// Gives `len` to the symbol at `at.p`, coming from sum `s` at cost `base`.
    fn relax(&mut self, at: &Position, (s, base): (usize, u64), len: u8) -> Option<()> {
        if len == 0 && at.count != 0 {
            return Some(());
        }
        let add = if len == 0 { 0 } else { 32usize >> len };
        let ns = s.saturating_add(add);
        let complete = ns == 32 && len != 0;
        if ns > 32 || (ns == 32 && !complete) || (complete && !at.rest_unused) {
            return Some(());
        }
        let header = u64::from(*CL_CODE_LENS.get(usize::from(len))?);
        let cost = base
            .saturating_add(header)
            .saturating_add(at.count.saturating_mul(u64::from(len)));
        let slot = self.cells.get_mut(at.p.saturating_add(1))?.get_mut(ns)?;
        if cost < slot.cost {
            *slot = Cell {
                cost,
                len,
                from: u8::try_from(s).ok()?,
            };
        }
        if complete && self.best.is_none_or(|(b, _)| cost < b) {
            self.best = Some((cost, at.p));
        }
        Some(())
    }
}

/// The best complete code length code starting at order position `hskip`.
fn complete_cl_code(hist: &[u32; NUM_CODE_LENGTH_SYMBOLS], hskip: u8) -> Option<ClCode> {
    let n = NUM_CODE_LENGTH_SYMBOLS;
    let start = usize::from(hskip);
    let mut dp = ClDp {
        cells: checked::filled(n.saturating_add(1), [UNREACHED; 33])?,
        best: None,
    };
    *dp.cells.get_mut(start)?.get_mut(0)? = Cell {
        cost: 0,
        len: 0,
        from: 0,
    };
    for p in start..n {
        let sym = *CODE_LENGTH_ORDER.get(p)?;
        let at = Position {
            p,
            count: u64::from(*hist.get(sym)?),
            rest_unused: CODE_LENGTH_ORDER
                .iter()
                .skip(p.saturating_add(1))
                .all(|&x| hist.get(x).is_some_and(|&h| h == 0)),
        };
        let row = *dp.cells.get(p)?;
        let reached = row.iter().enumerate().filter(|(_, c)| c.cost != u64::MAX);
        for (s, cell) in reached {
            for len in 0..=5u8 {
                dp.relax(&at, (s, cell.cost), len)?;
            }
        }
    }
    let (cost, last) = dp.best?;
    rebuild_cl(&dp.cells, hist, (hskip, last), cost)
}

/// Recovers the code of the DP optimum ending at order position `last`.
fn rebuild_cl(
    dp: &[[Cell; 33]],
    hist: &[u32; NUM_CODE_LENGTH_SYMBOLS],
    (hskip, last): (u8, usize),
    cost: u64,
) -> Option<ClCode> {
    let mut lengths = [0u8; NUM_CODE_LENGTH_SYMBOLS];
    let mut s = 32usize;
    let mut p = last.saturating_add(1);
    while p > usize::from(hskip) {
        let cell = dp.get(p)?.get(s)?;
        let sym = *CODE_LENGTH_ORDER.get(p.saturating_sub(1))?;
        *lengths.get_mut(sym)? = cell.len;
        s = usize::from(cell.from);
        p = p.saturating_sub(1);
    }
    let data_bits = lengths
        .iter()
        .zip(hist)
        .map(|(&l, &h)| u64::from(l).saturating_mul(u64::from(h)))
        .fold(0u64, u64::saturating_add);
    Some(ClCode {
        lengths,
        bits: lengths,
        hskip,
        last: u8::try_from(last).ok()?,
        header_bits: cost.saturating_sub(data_bits).saturating_add(2),
        data_bits,
    })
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

    #[test]
    fn cl_code_is_complete_and_no_worse() {
        let hist: [u32; 18] = [5, 0, 0, 0, 9, 30, 12, 3, 1, 0, 0, 0, 0, 0, 0, 0, 4, 2];
        let c = best_cl_code(&hist).unwrap();
        let kraft: u32 = c
            .lengths
            .iter()
            .filter(|&&l| l != 0)
            .map(|&l| 32 >> l)
            .sum();
        assert_eq!(kraft, 32);
        assert!(c.lengths.iter().zip(&hist).all(|(&l, &h)| h == 0 || l != 0));
        // One symbol: the one-symbol form costs 2 + 2 * 15 bits, but a
        // complete code with a spare symbol is cheaper here.
        let one = best_cl_code(&[0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap();
        assert!(total(&one) <= 32);
        let late = best_cl_code(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 900, 0, 0]).unwrap();
        assert_eq!((late.data_bits, late.last), (0, 17));
        assert_eq!(best_cl_code(&[0; 18]), None);
    }
}

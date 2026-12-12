//! Block splitting: an exact dynamic program (Viterbi) over block types
//! with a constant switch cost, plus helpers to convert between per-symbol
//! type labels and block splits.

use crate::types::Error;
use krapfli::ir::BlockSplit;

/// Largest number of decision bits the dynamic program may store.
const MAX_DECISION_BITS: usize = 1 << 31;

/// Chooses a block type for each of `n` symbols minimizing the sum of
/// `cost(i, t)` plus `switch` per change of type. `None` when the decision
/// table would be too large.
///
/// # Errors
/// [`Error::AllocationFailed`] if the decision table cannot be allocated.
pub(super) fn viterbi<F>(
    n: usize,
    num_types: usize,
    switch: f64,
    cost: F,
) -> Result<Option<Vec<u8>>, Error>
where
    F: Fn(usize, usize) -> f64,
{
    if num_types == 0 || num_types > 256 || n == 0 {
        return Ok(None);
    }
    let words = num_types.div_ceil(64);
    let Some(cells) = n.checked_mul(words) else {
        return Ok(None);
    };
    if cells.saturating_mul(64) > MAX_DECISION_BITS {
        return Ok(None);
    }
    let mut switched: Vec<u64> = Vec::new();
    switched
        .try_reserve_exact(cells)
        .map_err(|_| Error::AllocationFailed)?;
    switched.resize(cells, 0);
    let mut best_prev: Vec<u8> = Vec::new();
    best_prev
        .try_reserve_exact(n)
        .map_err(|_| Error::AllocationFailed)?;
    let mut acc = vec![0.0f64; num_types];
    for (i, row) in switched.chunks_exact_mut(words).enumerate() {
        let (min_t, min) = argmin(&acc);
        best_prev.push(u8::try_from(min_t).unwrap_or(0));
        let threshold = min + switch;
        for (t, a) in acc.iter_mut().enumerate() {
            if i > 0 && *a > threshold {
                *a = threshold;
                set_bit(row, t);
            }
            *a = *a - min + cost(i, t);
        }
    }
    let (mut t, _) = argmin(&acc);
    let mut out = vec![0u8; n];
    for i in (0..n).rev() {
        if let Some(o) = out.get_mut(i) {
            *o = u8::try_from(t).unwrap_or(0);
        }
        let row = switched.get(i.saturating_mul(words)..).unwrap_or(&[]);
        if get_bit(row, t) {
            t = usize::from(best_prev.get(i).copied().unwrap_or(0));
        }
    }
    Ok(Some(out))
}

fn argmin(v: &[f64]) -> (usize, f64) {
    let mut best = (0usize, f64::INFINITY);
    for (i, &x) in v.iter().enumerate() {
        if x < best.1 {
            best = (i, x);
        }
    }
    best
}

fn set_bit(row: &mut [u64], t: usize) {
    if let Some(w) = row.get_mut(t / 64) {
        *w |= 1u64.wrapping_shl(u32::try_from(t % 64).unwrap_or(0));
    }
}

fn get_bit(row: &[u64], t: usize) -> bool {
    row.get(t / 64)
        .is_some_and(|w| w.wrapping_shr(u32::try_from(t % 64).unwrap_or(0)) & 1 == 1)
}

/// Relabels types in first-occurrence order. Returns the number of types
/// used and `old -> new` (`None` for unused types).
pub(super) fn renumber(types: &mut [u8], num_types: usize) -> (usize, Vec<Option<u8>>) {
    let mut map: Vec<Option<u8>> = vec![None; num_types.max(1)];
    let mut next = 0u8;
    let mut used = 0usize;
    for t in types.iter_mut() {
        let Some(slot) = map.get_mut(usize::from(*t)) else {
            continue;
        };
        if let Some(v) = *slot {
            *t = v;
            continue;
        }
        *slot = Some(next);
        *t = next;
        next = next.saturating_add(1);
        used = used.saturating_add(1);
    }
    (used.max(1), map)
}

/// Runs of equal types as (type, length).
pub(super) fn runs(types: &[u8]) -> Vec<(u8, u32)> {
    let mut out: Vec<(u8, u32)> = Vec::new();
    for &t in types {
        match out.last_mut() {
            Some((last, len)) if *last == t => *len = len.saturating_add(1),
            _ => out.push((t, 1)),
        }
    }
    out
}

/// The block split of per-symbol `types` (already renumbered).
pub(super) fn to_split(types: &[u8], num_types: usize) -> BlockSplit {
    let r = runs(types);
    BlockSplit {
        num_types: u16::try_from(num_types.max(1)).unwrap_or(256),
        types: r.iter().map(|&(t, _)| t).collect(),
        lengths: r.iter().map(|&(_, l)| l).collect(),
    }
}

/// Per-symbol types of a block split covering `n` symbols.
pub(super) fn from_split(split: &BlockSplit, n: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(n);
    for (&t, &len) in split.types.iter().zip(&split.lengths) {
        let len = usize::try_from(len).unwrap_or(0);
        out.extend(core::iter::repeat_n(t, len));
    }
    out.resize(n, out.last().copied().unwrap_or(0));
    out
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::cast_precision_loss)]
mod tests {
    use super::*;

    #[test]
    fn dp_finds_blocks() {
        // Symbols 0..10 prefer type 0, 10..20 type 1.
        let cost = |i: usize, t: usize| if (i < 10) == (t == 0) { 0.0 } else { 3.0 };
        let out = viterbi(20, 2, 5.0, cost).unwrap().unwrap();
        assert_eq!(&out[..10], &[0; 10]);
        assert_eq!(&out[10..], &[1; 10]);
        // A switch costing more than the gain keeps one type.
        let out = viterbi(20, 2, 100.0, cost).unwrap().unwrap();
        assert!(out.iter().all(|&t| t == out[0]));
    }

    #[test]
    fn many_types() {
        let cost = |i: usize, t: usize| if t == (i / 5) % 70 { 0.0 } else { 9.0 };
        let out = viterbi(350, 70, 4.0, cost).unwrap().unwrap();
        for (i, &t) in out.iter().enumerate() {
            assert_eq!(usize::from(t), (i / 5) % 70);
        }
    }

    #[test]
    fn helpers() {
        let mut t = vec![2, 2, 0, 2, 1];
        let (n, map) = renumber(&mut t, 3);
        assert_eq!((n, t.clone()), (3, vec![0, 0, 1, 0, 2]));
        assert_eq!(map, vec![Some(1), Some(2), Some(0)]);
        let s = to_split(&t, n);
        assert_eq!(s.lengths, vec![2, 1, 1, 1]);
        assert_eq!(from_split(&s, 5), t);
        assert_eq!(runs(&[]), vec![]);
    }
}

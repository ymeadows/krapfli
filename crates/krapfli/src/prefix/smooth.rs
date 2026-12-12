//! Histogram smoothing that makes code lengths cheaper to run-length encode.
//!
//! Ported from `BrotliOptimizeHuffmanCountsForRle` in `c/enc/entropy_encode.c`
//! of Google Brotli v1.2.1 (MIT license). The smoothed histogram is only used
//! to derive candidate code lengths; costs are always measured against the
//! true histogram, and every symbol that occurs keeps a non-zero count.

use crate::checked;

/// Tolerance (24.8 fixed point) for joining a count into a stride.
const STREAK_LIMIT: i64 = 1240;

/// Returns a smoothed copy of `counts`, or `None` when smoothing does not apply.
#[must_use]
pub fn smooth_for_rle(counts: &[u32]) -> Option<Vec<u32>> {
    let nonzero = counts.iter().filter(|&&c| c != 0).count();
    if nonzero < 16 {
        return None;
    }
    let length = counts.iter().rposition(|&c| c != 0)?.saturating_add(1);
    let mut out: Vec<u32> = counts.to_vec();
    let body = out.get_mut(..length)?;
    let smallest = body.iter().copied().filter(|&c| c != 0).min()?;
    if smallest < 4 && length.saturating_sub(nonzero) < 6 {
        fill_isolated_zeros(body);
    }
    if nonzero < 28 {
        return Some(out);
    }
    let good = good_for_rle(body)?;
    collapse_strides(body, &good);
    Some(out)
}

/// Sets isolated zero counts between two non-zero counts to one.
fn fill_isolated_zeros(counts: &mut [u32]) {
    for i in 1..counts.len().saturating_sub(1) {
        let prev = counts.get(i.saturating_sub(1)).copied().unwrap_or(0);
        let next = counts.get(i.saturating_add(1)).copied().unwrap_or(0);
        if let Some(c) = counts.get_mut(i)
            && prev != 0
            && *c == 0
            && next != 0
        {
            *c = 1;
        }
    }
}

/// Marks runs that already code well: 5+ zeros or 7+ equal non-zero counts.
/// `None` if the allocation fails.
fn good_for_rle(counts: &[u32]) -> Option<Vec<bool>> {
    let mut good = checked::filled(counts.len(), false)?;
    let mut start = 0usize;
    while start < counts.len() {
        let value = counts.get(start).copied().unwrap_or(0);
        let run = counts
            .get(start..)
            .map_or(1, |r| r.iter().take_while(|&&c| c == value).count());
        let long = (value == 0 && run >= 5) || (value != 0 && run >= 7);
        if long && let Some(slots) = good.get_mut(start..start.saturating_add(run)) {
            slots.fill(true);
        }
        start = start.saturating_add(run.max(1));
    }
    Some(good)
}

/// Running state of the stride collapse.
struct Stride {
    len: usize,
    sum: u64,
    limit: i64,
}

fn initial_limit(counts: &[u32], i: usize) -> i64 {
    let n = counts.len();
    let at = |k: usize| i64::from(counts.get(k).copied().unwrap_or(0));
    if i.saturating_add(2) < n {
        let three = at(i)
            .saturating_add(at(i.saturating_add(1)))
            .saturating_add(at(i.saturating_add(2)));
        (three.saturating_mul(256) / 3).saturating_add(420)
    } else if i < n {
        at(i).saturating_mul(256)
    } else {
        0
    }
}

/// Replaces strides of similar counts by their average.
fn collapse_strides(counts: &mut [u32], good: &[bool]) {
    let n = counts.len();
    let mut s = Stride {
        len: 0,
        sum: 0,
        limit: initial_limit(counts, 0),
    };
    for i in 0..=n {
        let here = i64::from(counts.get(i).copied().unwrap_or(0));
        let diff = here.saturating_mul(256).saturating_sub(s.limit);
        let ends = i == n
            || good.get(i).copied().unwrap_or(false)
            || (i != 0 && good.get(i.saturating_sub(1)).copied().unwrap_or(false))
            || !(-STREAK_LIMIT..STREAK_LIMIT).contains(&diff);
        if ends {
            flush_stride(counts, i, &s);
            s.len = 0;
            s.sum = 0;
            s.limit = initial_limit(counts, i);
        }
        s.len = s.len.saturating_add(1);
        if i != n {
            s.sum = s
                .sum
                .saturating_add(u64::from(counts.get(i).copied().unwrap_or(0)));
            update_limit(&mut s);
        }
    }
}

fn update_limit(s: &mut Stride) {
    let len = u64::try_from(s.len).unwrap_or(u64::MAX).max(1);
    if s.len >= 4 {
        let avg = s
            .sum
            .saturating_mul(256)
            .saturating_add(len / 2)
            .checked_div(len)
            .unwrap_or(0);
        s.limit = i64::try_from(avg).unwrap_or(i64::MAX);
    }
    if s.len == 4 {
        s.limit = s.limit.saturating_add(120);
    }
}

/// Collapses the stride ending just before `end`, if it is long enough.
fn flush_stride(counts: &mut [u32], end: usize, s: &Stride) {
    if !(s.len >= 4 || (s.len >= 3 && s.sum == 0)) {
        return;
    }
    let len = u64::try_from(s.len).unwrap_or(u64::MAX).max(1);
    let mut value = s.sum.saturating_add(len / 2).checked_div(len).unwrap_or(0);
    if value == 0 {
        value = 1;
    }
    if s.sum == 0 {
        value = 0;
    }
    let value = u32::try_from(value).unwrap_or(u32::MAX);
    let start = end.saturating_sub(s.len);
    if let Some(run) = counts.get_mut(start..end) {
        run.fill(value);
    }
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
    fn small_histograms_untouched() {
        assert_eq!(smooth_for_rle(&[1, 2, 3]), None);
        assert_eq!(smooth_for_rle(&[0; 10]), None);
    }

    fn random_count(seed: &mut u64) -> u32 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let r = (*seed >> 40) as u32;
        if r.is_multiple_of(3) {
            0
        } else {
            r % 50 + (r % 7) * 100
        }
    }

    #[test]
    fn keeps_occurring_symbols() {
        let mut seed = 7u64;
        for _ in 0..200 {
            let counts: Vec<u32> = (0..256).map(|_| random_count(&mut seed)).collect();
            let Some(s) = smooth_for_rle(&counts) else {
                continue;
            };
            assert_eq!(s.len(), counts.len());
            assert!(counts.iter().zip(&s).all(|(a, b)| *a == 0 || *b != 0));
        }
    }

    #[test]
    fn flattens_similar_counts() {
        let counts: Vec<u32> = (0..64).map(|i| 1000 + (i % 3)).collect();
        let s = smooth_for_rle(&counts).unwrap();
        assert!(s.windows(2).filter(|w| w[0] != w[1]).count() < 8);
        let mut gaps = vec![2u32; 20];
        gaps[10] = 0;
        let filled = smooth_for_rle(&gaps).unwrap();
        assert_ne!(filled[10], 0);
    }
}

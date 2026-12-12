//! Header-aware code length search: lengths minimizing data bits plus the
//! exact bits of the code's definition.
//!
//! Seeds are optimal length-limited codes for every length limit (lower
//! limits use fewer distinct lengths, so their headers are often cheaper) and
//! the code of the RLE-smoothed histogram. The best seed is refined by local
//! search: one symbol takes the length of a neighbor (or moves by one), and
//! the Kraft sum is restored exactly by the cheapest compensating length
//! changes. Moves are scored by data bits plus the optimal run-length parse
//! under the current code length code costs; each search result is then
//! re-measured exactly and kept only if the exact total improves.

use crate::checked;
use crate::ir::PrefixCode;
use crate::prefix::build::data_cost;
use crate::prefix::read::INITIAL_REPEAT_LEN;
use crate::prefix::rle::{RunCoster, TokenCosts};
use crate::prefix::write::choose_encoding_with;
use crate::prefix::{CodeEffort, MAX_CODE_LEN, is_valid_code, optimal_code, smooth_for_rle};
use std::collections::VecDeque;

/// Seeds refined by local search, best first.
const SEARCHED_SEEDS: usize = 3;
/// Search rounds, each followed by an exact re-measurement.
const OUTER_ROUNDS: usize = 4;
/// Move attempts per search round, in passes over all symbols.
const PASSES: usize = 8;
/// Window widths of the flatten move.
const FLATTEN_WIDTHS: [usize; 5] = [3, 5, 8, 12, 16];
/// Compensating symbols tried per Kraft chunk.
const CANDIDATES: usize = 3;
/// Nesting of chunk splitting when no single symbol can compensate.
const MAX_SPLIT: u8 = 3;

/// Kraft weight of a length in units of `2^-15`.
fn weight(len: u8) -> i64 {
    if len == 0 || len > MAX_CODE_LEN {
        return 0;
    }
    1i64.wrapping_shl(u32::from(MAX_CODE_LEN.saturating_sub(len)))
}

/// Data bits plus exact definition bits of `code`, if it codes `hist`.
fn exact_total(hist: &[u32], code: &PrefixCode, alphabet: u32) -> Option<u64> {
    let size = usize::try_from(alphabet).ok()?;
    if !is_valid_code(code, size) {
        return None;
    }
    let data = data_cost(hist, code)?;
    let header = choose_encoding_with(code, alphabet, CodeEffort::Exact).bits();
    Some(data.saturating_add(header))
}

/// Candidate codes: optimal codes for every feasible length limit, and the
/// optimal code of the smoothed histogram.
fn seeds(hist: &[u32]) -> Vec<PrefixCode> {
    let mut out: Vec<PrefixCode> = Vec::new();
    for limit in (1..=MAX_CODE_LEN).rev() {
        let Some(code) = optimal_code(hist, limit) else {
            break;
        };
        if !out.contains(&code) {
            out.push(code);
        }
    }
    if let Some(code) = smooth_for_rle(hist).and_then(|s| optimal_code(&s, MAX_CODE_LEN))
        && !out.contains(&code)
    {
        out.push(code);
    }
    out
}

/// A code for `histogram` over `alphabet` symbols minimizing data bits plus
/// the exact bits of its definition (as [`choose_encoding_with`] with
/// [`CodeEffort::Exact`] writes it), found by a seeded local search.
///
/// The result is never worse by that measure than the optimal length-limited
/// code or the code of the RLE-smoothed histogram. Symbols that do not occur
/// may get a non-zero length when that makes the definition cheaper.
/// Returns `None` exactly when [`optimal_code`] would (with limit 15).
#[must_use]
pub fn search_code(hist: &[u32], alphabet: u32) -> Option<PrefixCode> {
    let first = optimal_code(hist, MAX_CODE_LEN)?;
    if matches!(first, PrefixCode::Single(_)) {
        return Some(first);
    }
    let mut ranked: Vec<(u64, PrefixCode)> = seeds(hist)
        .into_iter()
        .filter_map(|code| Some((exact_total(hist, &code, alphabet)?, code)))
        .collect();
    checked::sort_by_key(&mut ranked, |(total, _)| *total);
    let Some((mut best_total, mut best_code)) = ranked.first().cloned() else {
        return Some(first);
    };
    if hist.iter().filter(|&&c| c != 0).count() <= 4 {
        return Some(best_code);
    }
    for (total, code) in ranked.into_iter().take(SEARCHED_SEEDS) {
        let (t, c) = descend(hist, alphabet, (total, code));
        if t < best_total {
            best_total = t;
            best_code = c;
        }
    }
    Some(best_code)
}

/// Alternates local search and exact re-measurement from `start`.
fn descend(hist: &[u32], alphabet: u32, start: (u64, PrefixCode)) -> (u64, PrefixCode) {
    let (mut best_total, mut best_code) = start;
    for _ in 0..OUTER_ROUNDS {
        let PrefixCode::Lengths(lengths) = &best_code else {
            break;
        };
        let costs = choose_encoding_with(&best_code, alphabet, CodeEffort::Exact).token_costs();
        let Some(found) = Search::new(hist, lengths.clone(), &costs).run() else {
            break;
        };
        let code = PrefixCode::Lengths(found);
        match exact_total(hist, &code, alphabet) {
            Some(total) if total < best_total => {
                best_total = total;
                best_code = code;
            }
            _ => break,
        }
    }
    (best_total, best_code)
}

/// Adds `k` to the work list unless it is already there.
fn enqueue(queue: &mut VecDeque<usize>, queued: &mut [bool], k: usize) {
    if let Some(q) = queued.get_mut(k).filter(|q| !**q) {
        *q = true;
        queue.push_back(k);
    }
}

/// Local search state.
struct Search<'a> {
    hist: &'a [u32],
    /// Working lengths (the accepted lengths plus a tentative move).
    len: Vec<u8>,
    /// Accepted lengths.
    base: Vec<u8>,
    /// `prev[i]`: last non-zero accepted length before `i` (8 if none).
    prev: Vec<u8>,
    coster: RunCoster,
    /// Symbols with a non-zero length, per length, by increasing count.
    by_len: Vec<Vec<usize>>,
}

impl<'a> Search<'a> {
    fn new(hist: &'a [u32], len: Vec<u8>, costs: &TokenCosts) -> Self {
        let mut s = Self {
            hist,
            base: len.clone(),
            len,
            prev: Vec::new(),
            coster: RunCoster::new(costs),
            by_len: Vec::new(),
        };
        s.accept();
        s
    }

    fn count(&self, i: usize) -> i64 {
        i64::from(self.hist.get(i).copied().unwrap_or(0))
    }

    /// Makes the working lengths the accepted ones.
    fn accept(&mut self) {
        self.base.clone_from(&self.len);
        let mut last = INITIAL_REPEAT_LEN;
        self.prev.clear();
        for &l in &self.base {
            self.prev.push(last);
            if l != 0 {
                last = l;
            }
        }
        self.rebuild_lists();
    }

    /// Change of data plus run-length parse bits from the accepted lengths
    /// to the working lengths, which differ at most at `changed`.
    fn delta(&mut self, changed: &[usize]) -> i64 {
        let mut pos = changed.to_vec();
        pos.sort_unstable();
        pos.dedup();
        let mut total = 0i64;
        for &j in &pos {
            let now = i64::from(self.len.get(j).copied().unwrap_or(0));
            let was = i64::from(self.base.get(j).copied().unwrap_or(0));
            total = total.saturating_add(self.count(j).saturating_mul(now.saturating_sub(was)));
        }
        let mut k = 0usize;
        while let Some(&first) = pos.get(k) {
            let (a, prev) = self.window_start(first);
            let mut b = self.window_end(first);
            k = k.saturating_add(1);
            while let Some(&p) = pos.get(k).filter(|&&p| p <= b) {
                b = self.window_end(p);
                k = k.saturating_add(1);
            }
            let now = self.len.get(a..b).unwrap_or(&[]);
            let was = self.base.get(a..b).unwrap_or(&[]);
            let new = i64::from(self.coster.sequence_from(now, prev));
            let old = i64::from(self.coster.sequence_from(was, prev));
            total = total.saturating_add(new).saturating_sub(old);
        }
        total
    }

    /// Start of the run holding `p - 1` (a run boundary of both length
    /// vectors when nothing before `p` changed) and the non-zero length before it.
    fn window_start(&self, p: usize) -> (usize, u8) {
        let Some(mut q) = p.checked_sub(1) else {
            return (0, INITIAL_REPEAT_LEN);
        };
        while q > 0 && self.base.get(q.saturating_sub(1)) == self.base.get(q) {
            q = q.saturating_sub(1);
        }
        (q, self.prev.get(q).copied().unwrap_or(INITIAL_REPEAT_LEN))
    }

    /// End of the unchanged run after `p`, extended past one more run if it
    /// is a zero run, so the previous non-zero length there agrees.
    fn window_end(&self, p: usize) -> usize {
        let total = self.base.len();
        let run_end = |q: usize| -> usize {
            let v = self.base.get(q).copied();
            let mut e = q;
            while e < total && self.base.get(e).copied() == v {
                e = e.saturating_add(1);
            }
            e
        };
        let q = p.saturating_add(1);
        if q >= total {
            return total;
        }
        let e = run_end(q);
        if e >= total || self.base.get(q).copied() != Some(0) {
            return e;
        }
        run_end(e)
    }

    fn rebuild_lists(&mut self) {
        // One list per code length 0..=MAX_CODE_LEN.
        let mut lists: Vec<Vec<usize>> = Vec::from([const { Vec::new() }; 16]);
        for (i, &l) in self.len.iter().enumerate() {
            if let Some(list) = lists.get_mut(usize::from(l))
                && l != 0
            {
                list.push(i);
            }
        }
        for list in &mut lists {
            checked::sort_by_key(list, |&i| self.hist.get(i).copied().unwrap_or(0));
        }
        self.by_len = lists;
    }

    /// Tries moves from a work list until none improves; returns the lengths,
    /// or `None` if an allocation fails.
    fn run(mut self) -> Option<Vec<u8>> {
        let end = self
            .len
            .iter()
            .rposition(|&l| l != 0)
            .map_or(0, |p| p.saturating_add(1));
        let mut queue: VecDeque<usize> = (0..end).collect();
        let mut queued = checked::filled(end, true)?;
        let mut budget = end.saturating_mul(PASSES);
        while let Some(i) = queue.pop_front() {
            if let Some(q) = queued.get_mut(i) {
                *q = false;
            }
            budget = match budget.checked_sub(1) {
                Some(b) => b,
                None => break,
            };
            let single = self
                .targets(i)
                .into_iter()
                .find_map(|t| self.try_move(i, t));
            let Some(changed) = single.or_else(|| self.try_flatten(i, end)) else {
                continue;
            };
            let near = changed
                .iter()
                .flat_map(|&j| j.saturating_sub(1)..j.saturating_add(2).min(end));
            for k in near {
                enqueue(&mut queue, &mut queued, k);
            }
        }
        Some(self.len)
    }

    /// Lengths worth trying for symbol `i`.
    fn targets(&self, i: usize) -> Vec<u8> {
        let li = self.len.get(i).copied().unwrap_or(0);
        let used = self.count(i) != 0;
        let mut out: Vec<u8> = checked::with_capacity(4);
        let left = i.checked_sub(1).and_then(|j| self.len.get(j)).copied();
        let right = self.len.get(i.saturating_add(1)).copied();
        let around = [left, right];
        let steps = if li == 0 {
            [None, None]
        } else {
            [li.checked_sub(1), li.checked_add(1)]
        };
        for t in around.into_iter().chain(steps).flatten() {
            let ok = t != li && t <= MAX_CODE_LEN && (t != 0 || !used);
            if ok && !out.contains(&t) {
                out.push(t);
            }
        }
        if !used && li != 0 && !out.contains(&0) {
            out.push(0);
        }
        out
    }

    /// Sets `len[i] = t`, restores the Kraft sum, and keeps the change if the
    /// objective improves.
    fn try_move(&mut self, i: usize, t: u8) -> Option<Vec<usize>> {
        let old = self.len.get(i).copied()?;
        let mut undo = Vec::from([(i, old)]);
        self.set(i, t);
        let delta = weight(t).saturating_sub(weight(old));
        if self.compensate(delta, &mut undo) {
            let changed: Vec<usize> = undo.iter().map(|&(j, _)| j).collect();
            if self.delta(&changed) < 0 {
                self.accept();
                return Some(changed);
            }
        }
        for &(j, l) in undo.iter().rev() {
            self.set(j, l);
        }
        None
    }

    /// Gives the symbols after `i` (within a short window) the length of
    /// `i`, restores the Kraft sum, and keeps the best improving window.
    fn try_flatten(&mut self, i: usize, end: usize) -> Option<Vec<usize>> {
        let v = self.len.get(i).copied().filter(|&v| v != 0)?;
        let windows: Vec<(usize, usize)> = FLATTEN_WIDTHS
            .iter()
            .flat_map(|&width| {
                let right = (i, i.saturating_add(width).min(end));
                let left = (
                    i.saturating_add(1).saturating_sub(width),
                    i.saturating_add(1),
                );
                [right, left]
            })
            .collect();
        windows.into_iter().find_map(|w| self.try_window(v, w))
    }

    /// Sets every length in `lo..hi` to `v`, restores the Kraft sum, and
    /// keeps the change if it improves the objective.
    fn try_window(&mut self, v: u8, (lo, hi): (usize, usize)) -> Option<Vec<usize>> {
        let mut undo = Vec::new();
        let mut delta = 0i64;
        for j in lo..hi {
            let old = self.len.get(j).copied().unwrap_or(0);
            if old != v {
                undo.push((j, old));
                delta = delta.saturating_add(weight(v)).saturating_sub(weight(old));
                self.set(j, v);
            }
        }
        if undo.len() >= 2 && self.compensate(delta, &mut undo) {
            let changed: Vec<usize> = undo.iter().map(|&(j, _)| j).collect();
            if self.delta(&changed) < 0 {
                self.accept();
                return Some(changed);
            }
        }
        for &(j, l) in undo.iter().rev() {
            self.set(j, l);
        }
        None
    }

    fn set(&mut self, i: usize, l: u8) {
        if let Some(slot) = self.len.get_mut(i) {
            *slot = l;
        }
    }

    /// Changes other lengths so the Kraft sum moves by `-delta`.
    fn compensate(&mut self, delta: i64, undo: &mut Vec<(usize, u8)>) -> bool {
        let free = delta > 0;
        let amount = delta.unsigned_abs();
        for e in (0..=u32::from(MAX_CODE_LEN)).rev() {
            if amount.wrapping_shr(e) & 1 == 0 {
                continue;
            }
            let Ok(e) = u8::try_from(e) else {
                return false;
            };
            if !self.chunk(free, e, undo, 0) {
                return false;
            }
        }
        true
    }

    /// Frees (or consumes) `2^e` units of Kraft space with one length change,
    /// or by two half chunks.
    fn chunk(&mut self, free: bool, e: u8, undo: &mut Vec<(usize, u8)>, depth: u8) -> bool {
        let options = self.options(free, e, undo);
        let split_ok = e > 0 && depth < MAX_SPLIT;
        if options.is_empty() {
            return split_ok
                && self.chunk(free, e.saturating_sub(1), undo, depth.saturating_add(1))
                && self.chunk(free, e.saturating_sub(1), undo, depth.saturating_add(1));
        }
        let mut best: Option<(i64, usize, u8)> = None;
        let mut changed: Vec<usize> = undo.iter().map(|&(k, _)| k).collect();
        changed.push(0);
        for (j, to) in options {
            let Some(from) = self.len.get(j).copied() else {
                continue;
            };
            if let Some(last) = changed.last_mut() {
                *last = j;
            }
            self.set(j, to);
            let value = self.delta(&changed);
            self.set(j, from);
            if best.is_none_or(|(b, _, _)| value < b) {
                best = Some((value, j, to));
            }
        }
        let Some((_, j, to)) = best else {
            return false;
        };
        undo.push((j, self.len.get(j).copied().unwrap_or(0)));
        self.set(j, to);
        true
    }

    /// Single length changes that move the Kraft sum by `2^e` in the needed
    /// direction: cheapest first, at most [`CANDIDATES`].
    fn options(&self, free: bool, e: u8, undo: &[(usize, u8)]) -> Vec<(usize, u8)> {
        let taken = |j: usize| undo.iter().any(|&(k, _)| k == j);
        let mut out = checked::with_capacity(CANDIDATES.saturating_add(1));
        // Lengthening m -> m + 1 frees 2^(14 - m); shortening m -> m - 1 consumes 2^(15 - m).
        let m = if free {
            14u8.checked_sub(e)
        } else {
            15u8.checked_sub(e)
        };
        let Some(m) = m.filter(|&m| (free && m >= 1) || (!free && m >= 2)) else {
            return out;
        };
        let list = self
            .by_len
            .get(usize::from(m))
            .map_or(&[][..], Vec::as_slice);
        let picks: Box<dyn Iterator<Item = &usize>> = if free {
            Box::new(list.iter())
        } else {
            Box::new(list.iter().rev())
        };
        for &j in picks.filter(|&&j| !taken(j)).take(CANDIDATES) {
            let to = if free {
                m.saturating_add(1)
            } else {
                m.saturating_sub(1)
            };
            out.push((j, to));
        }
        if free {
            self.unused_removal(e, &taken, &mut out);
        }
        out
    }

    /// Removing an unused symbol of length `15 - e` frees `2^e`.
    fn unused_removal(&self, e: u8, taken: &dyn Fn(usize) -> bool, out: &mut Vec<(usize, u8)>) {
        let Some(m) = MAX_CODE_LEN.checked_sub(e).filter(|&m| m >= 1) else {
            return;
        };
        let list = self
            .by_len
            .get(usize::from(m))
            .map_or(&[][..], Vec::as_slice);
        if let Some(&j) = list
            .iter()
            .take_while(|&&j| self.count(j) == 0)
            .find(|&&j| !taken(j))
        {
            out.push((j, 0));
        }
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
    clippy::cast_possible_truncation,
    clippy::excessive_nesting
)]
mod tests {
    use super::*;
    use crate::bit_reader::BitReader;
    use crate::bit_writer::{BitSink, BitWriter};
    use crate::error::Budget;
    use crate::prefix::kraft_sum;
    use crate::prefix::read::read_prefix_code;
    use crate::prefix::write::write_encoding;

    fn next(seed: &mut u64) -> u32 {
        *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (*seed >> 33) as u32
    }

    fn random_hist(alphabet: usize, seed: &mut u64) -> Vec<u32> {
        let mut hist = vec![0u32; alphabet];
        let density = next(seed) % 4;
        for h in &mut hist {
            let r = next(seed);
            *h = match (r % 8, density) {
                (0..=2, 0) | (0, _) => 0,
                (3, _) => r % 3,
                (4, _) => r % 1000,
                _ => r % 20,
            };
        }
        hist
    }

    #[test]
    fn search_is_valid_and_never_worse() {
        let mut seed = 5u64;
        for alphabet in [18usize, 26, 64, 256, 704] {
            for _ in 0..25 {
                let hist = random_hist(alphabet, &mut seed);
                let a = alphabet as u32;
                let base = optimal_code(&hist, 15).unwrap();
                let found = search_code(&hist, a).unwrap();
                let PrefixCode::Lengths(l) = &found else {
                    assert!(matches!(base, PrefixCode::Single(_)));
                    continue;
                };
                assert_eq!(kraft_sum(l), Some(1 << 15));
                assert!(l.iter().all(|&x| x <= 15));
                assert!(hist.iter().zip(l).all(|(&c, &x)| c == 0 || x != 0));
                let fast = data_cost(&hist, &base).unwrap()
                    + choose_encoding_with(&base, a, CodeEffort::Fast).bits();
                assert!(exact_total(&hist, &found, a).unwrap() <= fast);
                // The definition round-trips through the parser.
                let enc = choose_encoding_with(&found, a, CodeEffort::Exact);
                let mut w = BitWriter::new();
                write_encoding(&mut w, &enc, a);
                assert_eq!(w.bit_len(), enc.bits());
                let bytes = w.finish();
                let back =
                    read_prefix_code(&mut BitReader::new(&bytes), a, &mut Budget::new(usize::MAX));
                assert_eq!(back.unwrap(), found);
            }
        }
    }

    #[test]
    fn weights() {
        assert_eq!(weight(0), 0);
        assert_eq!(weight(1), 1 << 14);
        assert_eq!(weight(15), 1);
        assert_eq!(weight(16), 0);
    }
}

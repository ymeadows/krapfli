//! Short distance code candidates: the 16 codes of every start's cache and
//! the implicit last distance.

use super::{Evaluator, Short};
use crate::parse::codes::{copy_code, resolve};
use crate::parse::graph::{Graph, KIND_IMPLICIT, Start};
use core::ops::Range;

impl Evaluator<'_> {
    /// Longest match at backward distance `dist` (0 unless its first two
    /// bytes match); see [`super::runs::RunTable`].
    fn match_len(&mut self, dist: u32) -> u32 {
        let Some((b0, b1)) = self.pair else {
            return 0;
        };
        let Some(src) = self
            .abs
            .checked_sub(usize::try_from(dist).unwrap_or(usize::MAX))
        else {
            return 0;
        };
        match (self.data.get(src), self.data.get(src.saturating_add(1))) {
            (Some(&x0), Some(&x1)) if x0 == b0 && x1 == b1 => {}
            _ => return 0,
        }
        let limit = self.avail.min(self.compare_limit);
        self.runs.len(self.data, self.abs, dist, limit)
    }

    /// Finds the matching short codes of every start; returns the longest match.
    pub(super) fn load_short_hits(&mut self, starts: &[Start]) -> u32 {
        self.hits.clear();
        self.pair = if self.avail >= 2 {
            let byte = |at: usize| self.data.get(at).copied();
            byte(self.abs).zip(byte(self.abs.saturating_add(1)))
        } else {
            None
        };
        self.cache_hits.clear();
        self.start_hits.clear();
        self.sym_ready = false;
        for st in starts {
            let range = self.hits_for(st.cache);
            self.start_hits.push((range.start, range.end));
        }
        self.hits.iter().map(|h| h.len).max().unwrap_or(0)
    }

    /// Relaxes the short code candidates found by [`Self::load_short_hits`].
    pub(super) fn short_codes(&mut self, g: &mut Graph, starts: &[Start]) {
        for (t, st) in starts.iter().enumerate() {
            let Some(&(lo, hi)) = self.start_hits.get(t) else {
                continue;
            };
            if lo < hi {
                self.short_start(g, t, st, lo..hi);
            }
        }
    }

    /// Distance symbol costs of the 16 short codes in the 4 distance contexts.
    fn load_short_symbols(&mut self) {
        let model = self.inp.model;
        for (ctx, row) in self.short_sym.iter_mut().enumerate() {
            let tree = model.dist_tree(self.dist_type, ctx);
            for (code, slot) in row.iter_mut().enumerate() {
                *slot = model.dist_symbol(tree, code);
            }
        }
        self.sym_ready = true;
    }

    /// The short code candidates of one start.
    fn short_start(&mut self, g: &mut Graph, t: usize, st: &Start, range: Range<usize>) {
        let longest = self
            .hits
            .get(range.clone())
            .map_or(0, |h| h.iter().map(|x| x.len).max().unwrap_or(0));
        if !self.sym_ready {
            self.load_short_symbols();
        }
        self.load_start_commands(t, longest);
        for i in range {
            if let Some(&hit) = self.hits.get(i) {
                self.short_run(g, st, hit);
            }
        }
    }

    /// The matching short codes of a cache, computed once per distinct cache
    /// and position: a range of `self.hits`.
    fn hits_for(&mut self, cache: [u32; 4]) -> Range<usize> {
        if let Some(&(_, r)) = self.cache_hits.iter().find(|(c, _)| *c == cache) {
            return r.0..r.1;
        }
        let lo = self.hits.len();
        let last = self.family_mask(cache[0]);
        let second = self.family_mask(cache[1]);
        for code in 0..16u8 {
            let may_match = match code {
                0 => last & 1,
                1 => second & 1,
                4..=9 => last >> code.saturating_sub(3),
                10..=15 => second >> code.saturating_sub(9),
                _ => 1,
            };
            if may_match & 1 == 0 {
                continue;
            }
            let Some(dist) = resolve(cache, code).filter(|&d| d <= self.max_dist) else {
                continue;
            };
            let len = self.match_len(dist);
            if len >= 2 {
                self.hits.push(Short { code, dist, len });
            }
        }
        let hi = self.hits.len();
        self.cache_hits.push((cache, (lo, hi)));
        lo..hi
    }

    /// Which of the seven short codes derived from cache entry `v` (distances
    /// `v`, `v - 1`, `v + 1`, `v - 2`, `v + 2`, `v - 3`, `v + 3`, bits 0 to 6)
    /// may match the two bytes at the position; a clear bit is certain not
    /// to. All eight source bytes are compared at once.
    fn family_mask(&self, v: u32) -> u8 {
        const ONES: u64 = 0x0101_0101_0101_0101;
        const HIGHS: u64 = 0x8080_8080_8080_8080;
        /// Source byte lane of each code, from distance `v + 3` at lane 0.
        const LANES: [u32; 7] = [3, 4, 2, 5, 1, 6, 0];
        let Some((b0, b1)) = self.pair else {
            return 0;
        };
        let base = usize::try_from(v)
            .ok()
            .and_then(|v| v.checked_add(3))
            .and_then(|back| self.abs.checked_sub(back));
        let window = base.and_then(|b| self.data.get(b..b.checked_add(8)?));
        let Some(Ok(bytes)) = window.map(<[u8; 8]>::try_from) else {
            return 0x7F;
        };
        let x = u64::from_le_bytes(bytes);
        let zero_lanes = |b: u8| {
            let t = x ^ ONES.wrapping_mul(u64::from(b));
            t.wrapping_sub(ONES) & !t & HIGHS
        };
        let pass = zero_lanes(b0) & (zero_lanes(b1) >> 8);
        let mut mask = 0u8;
        for (k, lane) in LANES.iter().enumerate() {
            let bit = pass
                .checked_shr(lane.saturating_mul(8).saturating_add(7))
                .unwrap_or(0)
                & 1;
            mask |= u8::try_from(bit).unwrap_or(1) << k;
        }
        mask
    }

    /// Command costs of start `t` for every copy code a copy of up to `longest`
    /// bytes uses (explicit and implicit distance), including the start's base.
    fn load_start_commands(&mut self, t: usize, longest: u32) {
        let Some(p) = self.prep.get(t).copied() else {
            return;
        };
        let need = copy_code(longest);
        for (cc, slot) in self
            .start_cmd
            .iter_mut()
            .enumerate()
            .take(need.saturating_add(1))
        {
            *slot = (p.explicit_at(cc), p.implicit_at(cc));
        }
    }

    /// Every candidate of a single hit.
    fn short_run(&self, g: &mut Graph, st: &Start, sh: Short) {
        let Short { code, dist, len } = sh;
        let push = (code != 0).then_some(dist);
        let mut arr = Self::arrival_from(st, 0.0, push);
        arr.dist = dist;
        let syms: [f64; 4] = core::array::from_fn(|ctx| {
            self.short_sym
                .get(ctx)
                .and_then(|row| row.get(usize::from(code)))
                .copied()
                .unwrap_or(f64::INFINITY)
        });
        self.each_len(len, |l| {
            let (cc, ctx) = self.len_code(l);
            let (explicit, implicit) = self
                .start_cmd
                .get(cc)
                .copied()
                .unwrap_or((f64::INFINITY, f64::INFINITY));
            let to = self.s.saturating_add(usize::try_from(l).unwrap_or(0));
            let cost = explicit + syms.get(ctx).copied().unwrap_or(f64::INFINITY);
            if cost < g.threshold(to) {
                arr.cost = cost;
                arr.len = l;
                arr.kind = code;
                g.relax(to, &arr);
            }
            if code == 0 && implicit < g.threshold(to) {
                arr.cost = implicit;
                arr.len = l;
                arr.kind = KIND_IMPLICIT;
                g.relax(to, &arr);
            }
        });
    }
}

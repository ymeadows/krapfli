//! Short distance code candidates: the 16 codes of every start's cache and
//! the implicit last distance.

use super::{Evaluator, Prep, Short};
use crate::parse::codes::{copy_code, distance_context, resolve};
use crate::parse::graph::{Graph, KIND_IMPLICIT, Start};
use core::ops::Range;
use krapfli_lz::longest_match_at_distance;

impl Evaluator<'_> {
    /// Longest match at backward distance `dist`, memoized per position.
    fn match_len(&mut self, dist: u32) -> u32 {
        let src = self
            .abs
            .saturating_sub(usize::try_from(dist).unwrap_or(usize::MAX));
        let byte = |at: usize| self.data.get(at).copied();
        let next = |at: usize| byte(at.saturating_add(1));
        if self.avail < 2 || byte(src) != byte(self.abs) || next(src) != next(self.abs) {
            return 0;
        }
        if let Some(&(_, len)) = self.memo.iter().find(|(d, _)| *d == dist) {
            return len;
        }
        let limit = self.avail.min(self.compare_limit);
        let len = longest_match_at_distance(
            self.data,
            self.abs,
            usize::try_from(dist).unwrap_or(usize::MAX),
            usize::try_from(limit).unwrap_or(0),
        );
        let len = u32::try_from(len).unwrap_or(0);
        self.memo.push((dist, len));
        len
    }

    /// Finds the matching short codes of every start; returns the longest match.
    pub(super) fn load_short_hits(&mut self, starts: &[Start]) -> u32 {
        self.memo.clear();
        self.hits.clear();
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
        self.load_start_commands(t, st, longest);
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
        for code in 0..16u8 {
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

    /// Command costs of start `t` for every copy code a copy of up to `longest`
    /// bytes uses (explicit and implicit distance), including the start's base.
    fn load_start_commands(&mut self, t: usize, st: &Start, longest: u32) {
        let model = self.inp.model;
        let p = self.prep.get(t).copied().unwrap_or(Prep {
            base: f64::INFINITY,
            ins: 0,
        });
        let need = copy_code(longest);
        for (cc, slot) in self
            .start_cmd
            .iter_mut()
            .enumerate()
            .take(need.saturating_add(1))
        {
            *slot = (
                p.base + model.command(st.cmd_type, p.ins, cc, false),
                p.base + model.command(st.cmd_type, p.ins, cc, true),
            );
        }
    }

    fn short_run(&self, g: &mut Graph, st: &Start, sh: Short) {
        let Short { code, dist, len } = sh;
        let push = (code != 0).then_some(dist);
        let mut arr = Self::arrival_from(st, 0.0, push);
        arr.dist = dist;
        let sym_of = |l: u32| {
            self.short_sym
                .get(distance_context(l))
                .and_then(|row| row.get(usize::from(code)))
                .copied()
                .unwrap_or(f64::INFINITY)
        };
        self.each_len(len, |l| {
            let (explicit, implicit) = self
                .start_cmd
                .get(copy_code(l))
                .copied()
                .unwrap_or((f64::INFINITY, f64::INFINITY));
            let to = self.s.saturating_add(usize::try_from(l).unwrap_or(0));
            arr.cost = explicit + sym_of(l);
            arr.len = l;
            arr.kind = code;
            g.relax(to, &arr);
            if code == 0 {
                arr.cost = implicit;
                arr.kind = KIND_IMPLICIT;
                g.relax(to, &arr);
            }
        });
    }
}

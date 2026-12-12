//! Work plans derived from the effort level, and the seeded random source.

use crate::types::Effort;

/// One sub-pass of the entropy optimizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// Optimize the literal block split, context modes, and context map.
    Literals,
    /// Optimize the command block split.
    Commands,
    /// Optimize the distance block split and context map.
    Distances,
    /// Search the distance parameters (NPOSTFIX, NDIRECT).
    DistanceParams,
    /// Choose literal context modes per block type (within literals).
    Modes,
    /// Re-split blocks by dynamic programming (within each category).
    Resplit,
    /// Try fresh splits from scratch in addition to the incoming one.
    Fresh,
    /// Cluster context maps from scratch in addition to refining the incoming one.
    Scratch,
}

impl Pass {
    const fn bit(self) -> u16 {
        match self {
            Self::Literals => 1,
            Self::Commands => 2,
            Self::Distances => 4,
            Self::DistanceParams => 8,
            Self::Modes => 16,
            Self::Resplit => 32,
            Self::Fresh => 64,
            Self::Scratch => 128,
        }
    }
}

/// A set of enabled sub-passes, for ablation studies. Disabling a pass
/// leaves that part of the meta-block as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Passes(u16);

impl Default for Passes {
    fn default() -> Self {
        Self::all()
    }
}

impl Passes {
    /// Every pass enabled.
    #[must_use]
    pub const fn all() -> Self {
        Self(0xFF)
    }

    /// No pass enabled.
    #[must_use]
    pub const fn none() -> Self {
        Self(0)
    }

    /// This set without `pass`.
    #[must_use]
    pub const fn without(self, pass: Pass) -> Self {
        Self(self.0 & !pass.bit())
    }

    /// This set with `pass`.
    #[must_use]
    pub const fn with(self, pass: Pass) -> Self {
        Self(self.0 | pass.bit())
    }

    /// Whether `pass` is enabled.
    #[must_use]
    pub const fn has(self, pass: Pass) -> bool {
        self.0 & pass.bit() != 0
    }
}

/// Work limits for one optimization run.
#[derive(Debug, Clone)]
pub(super) struct Plan {
    /// Rounds over all categories.
    pub(super) outer: usize,
    /// Engine rounds per candidate.
    pub(super) rounds: usize,
    /// Lloyd passes per re-clustering.
    pub(super) refine_iters: usize,
    /// Local search passes per re-clustering.
    pub(super) move_passes: usize,
    /// Multipliers of the base switch cost to try (literals).
    pub(super) switch_scales: Vec<f64>,
    /// Multipliers of the base switch cost to try (commands and distances).
    pub(super) switch_scales_cheap: Vec<f64>,
    /// Fresh splits as (type count, order-0 Lloyd iterations).
    pub(super) fresh_types: Vec<(usize, usize)>,
    /// Fresh splits of commands and distances (cheap categories).
    pub(super) fresh_types_cheap: Vec<(usize, usize)>,
    /// Type counts the incoming split is coarsened to.
    pub(super) coarse_types: Vec<usize>,
    /// Order-0 Lloyd iterations of random restarts.
    pub(super) lloyd: usize,
    /// Distance parameter candidates refined and checked exactly.
    pub(super) dist_top: usize,
    /// Random restarts per category.
    pub(super) restarts: usize,
    /// Merge trees scoring with the context map.
    pub(super) map_aware: bool,
    /// Cluster count below which from-scratch clustering merges globally.
    pub(super) global: usize,
    /// Enabled sub-passes.
    pub(super) passes: Passes,
    /// Worker threads (at least 1).
    pub(super) threads: usize,
}

impl Plan {
    /// The plan for `effort` with the given passes enabled, on `threads`
    /// worker threads.
    pub(super) fn new(effort: &Effort, passes: Passes, threads: usize) -> Self {
        // Every tier also tries every candidate of the tiers below it, so a
        // higher level never misses a starting point a lower level has.
        let mut p = Self::quick(passes);
        let tiers: [(u32, Tier); 3] = [
            (5, Self::moderate),
            (50, Self::extreme),
            (500, Self::research),
        ];
        for (from, tier) in tiers {
            if effort.level >= from {
                p = tier(passes).including(&p);
            }
        }
        if !passes.has(Pass::Fresh) {
            p.fresh_types.clear();
            p.coarse_types.clear();
            p.fresh_types_cheap.clear();
            p.restarts = 0;
        }
        p.threads = threads.max(1);
        p
    }

    /// This plan with the candidates of `lower` added: its switch scales,
    /// fresh splits, and coarsenings (scalar settings stay this plan's).
    fn including(mut self, lower: &Self) -> Self {
        union_f64(&mut self.switch_scales, &lower.switch_scales);
        union_f64(&mut self.switch_scales_cheap, &lower.switch_scales_cheap);
        union(&mut self.fresh_types, &lower.fresh_types);
        union(&mut self.fresh_types_cheap, &lower.fresh_types_cheap);
        union(&mut self.coarse_types, &lower.coarse_types);
        self
    }

    /// Level 1 to 4: one pass with the incoming split.
    fn quick(passes: Passes) -> Self {
        Self {
            outer: 1,
            rounds: 2,
            refine_iters: 4,
            move_passes: 1,
            global: 512,
            switch_scales: vec![0.2, 1.0],
            switch_scales_cheap: vec![0.15, 0.4, 1.0],
            fresh_types: seeds(&[], 0),
            coarse_types: vec![],
            fresh_types_cheap: seeds(&[8, 32], 0),
            lloyd: 0,
            dist_top: 2,
            restarts: 0,
            map_aware: true,
            passes,
            threads: 1,
        }
    }

    /// Level 5 to 49: several switch costs and a few fresh splits.
    fn moderate(passes: Passes) -> Self {
        Self {
            outer: 2,
            rounds: 12,
            refine_iters: 10,
            move_passes: 2,
            global: 1024,
            switch_scales: vec![0.15, 0.25, 0.4, 0.6, 1.0, 1.6],
            switch_scales_cheap: vec![0.1, 0.15, 0.25, 0.4, 0.6, 1.0, 1.6],
            fresh_types: seeds(&[1, 8], 4),
            coarse_types: vec![64, 16],
            fresh_types_cheap: seeds(&[1, 4, 16, 32, 64], 4),
            lloyd: 4,
            dist_top: 4,
            restarts: 0,
            map_aware: true,
            passes,
            threads: 1,
        }
    }

    /// Level 50 to 499: wide switch cost sweeps, many fresh splits, restarts.
    fn extreme(passes: Passes) -> Self {
        Self {
            outer: 3,
            rounds: 12,
            refine_iters: 20,
            move_passes: 6,
            global: 2048,
            switch_scales: vec![
                0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0, 1.25, 1.6, 2.2,
            ],
            switch_scales_cheap: vec![
                0.08, 0.12, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0, 1.3, 1.6, 2.2,
            ],
            fresh_types: seeds(&[1, 2, 4, 8, 16, 32], 8),
            coarse_types: vec![128, 64, 32, 16, 8, 4],
            fresh_types_cheap: seeds(&[1, 2, 4, 8, 16, 24, 32, 48, 64, 96, 128], 8),
            lloyd: 8,
            dist_top: 12,
            restarts: 2,
            map_aware: true,
            passes,
            threads: 1,
        }
    }

    /// Level 500 and up: research-grade search.
    fn research(passes: Passes) -> Self {
        Self {
            outer: 4,
            rounds: 25,
            refine_iters: 40,
            move_passes: 20,
            global: 4096,
            switch_scales: vec![
                0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.7, 0.85, 1.0, 1.2, 1.4, 1.7, 2.0, 2.5, 3.2,
            ],
            switch_scales_cheap: vec![
                0.05, 0.08, 0.1, 0.12, 0.15, 0.18, 0.2, 0.25, 0.3, 0.35, 0.4, 0.5, 0.6, 0.7, 0.85,
                1.0, 1.2, 1.4, 1.7, 2.0, 2.5, 3.2,
            ],
            fresh_types: seeds(&[1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128], 12),
            coarse_types: vec![256, 192, 128, 96, 64, 48, 32, 24, 16, 12, 8, 6, 4, 3, 2],
            fresh_types_cheap: seeds(
                &[1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256],
                12,
            ),
            lloyd: 12,
            dist_top: 64,
            restarts: 8,
            map_aware: true,
            passes,
            threads: 1,
        }
    }
}

/// A plan constructor of one effort tier.
type Tier = fn(Passes) -> Plan;

/// Fresh split seeds of `types` with `lloyd` Lloyd iterations each.
fn seeds(types: &[usize], lloyd: usize) -> Vec<(usize, usize)> {
    types.iter().map(|&k| (k, lloyd)).collect()
}

/// Appends the items of `extra` missing from `items`.
fn union<T: PartialEq + Copy>(items: &mut Vec<T>, extra: &[T]) {
    for &x in extra {
        if !items.contains(&x) {
            items.push(x);
        }
    }
}

/// Appends the values of `extra` missing from `items` (compared bitwise).
fn union_f64(items: &mut Vec<f64>, extra: &[f64]) {
    for &x in extra {
        if !items.iter().any(|y| y.to_bits() == x.to_bits()) {
            items.push(x);
        }
    }
}

/// A small xorshift generator; equal seeds give equal sequences.
#[derive(Debug, Clone)]
pub(super) struct Rng(u64);

impl Rng {
    /// A generator for `seed`.
    pub(super) fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    /// Next raw value.
    pub(super) fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0.wrapping_shl(13);
        self.0 ^= self.0.wrapping_shr(7);
        self.0 ^= self.0.wrapping_shl(17);
        self.0
    }

    /// Uniform-ish value in `0..n` (`0` when `n == 0`).
    pub(super) fn below(&mut self, n: usize) -> usize {
        let n64 = u64::try_from(n).unwrap_or(u64::MAX);
        usize::try_from(self.next_u64().checked_rem(n64).unwrap_or(0)).unwrap_or(0)
    }

    /// A value in `[lo, hi)`.
    pub(super) fn uniform(&mut self, lo: f64, hi: f64) -> f64 {
        let bits = u32::try_from(self.next_u64().wrapping_shr(40)).unwrap_or(0);
        lo + (hi - lo) * f64::from(bits) / 16_777_216.0
    }
}

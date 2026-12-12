//! Histogram clustering: assigning units (block type and context pairs) to
//! prefix code trees.
//!
//! Two moves are used: Lloyd-style reassignment of every unit to the tree
//! that codes it most cheaply (iterated to a fixed point), and greedy
//! agglomerative merging of trees by estimated cost, optionally continuing
//! past the point where merges stop paying for themselves to account for
//! the context map, whose cost falls with fewer trees.

use super::cost::{bit_table, context_map_bits, tree_estimate};

/// Unit histograms stored densely, one row of `alphabet` counts per unit.
#[derive(Debug, Clone)]
pub(super) struct Units {
    pub(super) counts: Vec<u32>,
    pub(super) alphabet: usize,
}

impl Units {
    /// Number of units.
    pub(super) fn len(&self) -> usize {
        self.counts.len().checked_div(self.alphabet).unwrap_or(0)
    }

    /// Row of unit `u`.
    pub(super) fn row(&self, u: usize) -> &[u32] {
        let start = u.saturating_mul(self.alphabet);
        self.counts
            .get(start..start.saturating_add(self.alphabet))
            .unwrap_or(&[])
    }

    fn is_empty_unit(&self, u: usize) -> bool {
        self.row(u).iter().all(|&c| c == 0)
    }

    /// Sparse (symbol, count) list of unit `u`.
    fn sparse(&self, u: usize) -> Vec<(usize, u32)> {
        self.row(u)
            .iter()
            .enumerate()
            .filter(|&(_, &c)| c != 0)
            .map(|(s, &c)| (s, c))
            .collect()
    }
}

/// Adds `src` into `dst`.
fn add_into(dst: &mut [u32], src: &[u32]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d = d.saturating_add(s);
    }
}

/// Histograms of the trees of `assign` (`trees` rows).
pub(super) fn tree_hists(units: &Units, assign: &[u8], trees: usize) -> Vec<Vec<u32>> {
    let mut out = vec![vec![0u32; units.alphabet]; trees.max(1)];
    for (u, &t) in assign.iter().enumerate() {
        if let Some(h) = out.get_mut(usize::from(t)) {
            add_into(h, units.row(u));
        }
    }
    out
}

/// Renumbers trees in first-occurrence order and drops unused ones; returns the tree count.
pub(super) fn compact(assign: &mut [u8]) -> usize {
    let (n, _) = super::split::renumber(assign, 256);
    n
}

/// Gives every empty unit the tree of the unit before it (cheap context map runs).
pub(super) fn fill_empty(units: &Units, assign: &mut [u8]) {
    let mut prev = 0u8;
    for (u, a) in assign.iter_mut().enumerate() {
        if units.is_empty_unit(u) {
            *a = prev;
        }
        prev = *a;
    }
}

/// One Lloyd pass: every non-empty unit moves to its cheapest tree.
/// Returns whether anything moved.
fn reassign_pass(units: &Units, assign: &mut [u8], trees: usize) -> bool {
    let hists = tree_hists(units, assign, trees);
    let a = units.alphabet;
    let mut tables = vec![0.0f64; trees.saturating_mul(a)];
    for (h, out) in hists.iter().zip(tables.chunks_exact_mut(a.max(1))) {
        bit_table(h, out);
    }
    let mut moved = false;
    for (u, slot) in assign.iter_mut().enumerate() {
        let sparse = units.sparse(u);
        if sparse.is_empty() {
            continue;
        }
        let cost_in = |table: &[f64]| -> f64 {
            sparse
                .iter()
                .map(|&(s, c)| f64::from(c) * table.get(s).copied().unwrap_or(0.0))
                .sum()
        };
        let current = usize::from(*slot);
        let mut best = (current, f64::INFINITY);
        if let Some(t) = tables.chunks_exact(a.max(1)).nth(current) {
            best.1 = cost_in(t);
        }
        for (t, table) in tables.chunks_exact(a.max(1)).enumerate() {
            let c = cost_in(table);
            if c < best.1 - 1e-9 {
                best = (t, c);
            }
        }
        if best.0 != current {
            *slot = u8::try_from(best.0).unwrap_or(*slot);
            moved = true;
        }
    }
    moved
}

/// Reassigns units to their cheapest trees until nothing moves (at most
/// `iters` passes). Returns the tree count after compaction.
pub(super) fn refine(units: &Units, assign: &mut [u8], iters: usize) -> usize {
    let mut trees = compact(assign);
    for _ in 0..iters {
        if !reassign_pass(units, assign, trees) {
            break;
        }
        trees = compact(assign);
    }
    fill_empty(units, assign);
    compact(assign)
}

/// A set of clusters being merged.
struct Pool {
    hists: Vec<Vec<u32>>,
    cost: Vec<f64>,
    alive: Vec<bool>,
    /// Cluster of every item.
    of_item: Vec<usize>,
}

/// How far greedy merging goes.
#[derive(Debug, Clone, Copy)]
pub(super) struct MergeRule {
    /// Merges are forced while there are more clusters than this.
    pub(super) max_clusters: usize,
    /// Continue past non-improving merges, scoring with the context map.
    pub(super) map_aware: bool,
}

fn merged_cost(a: &[u32], b: &[u32]) -> f64 {
    let h: Vec<u32> = a
        .iter()
        .zip(b)
        .map(|(&x, &y)| x.saturating_add(y))
        .collect();
    tree_estimate(&h)
}

impl Pool {
    fn new(hists: Vec<Vec<u32>>) -> Self {
        let cost = hists.iter().map(|h| tree_estimate(h)).collect();
        let n = hists.len();
        Self {
            hists,
            cost,
            alive: vec![true; n],
            of_item: (0..n).collect(),
        }
    }

    fn alive_count(&self) -> usize {
        self.alive.iter().filter(|&&a| a).count()
    }

    fn delta(&self, i: usize, j: usize) -> f64 {
        match (self.hists.get(i), self.hists.get(j)) {
            (Some(a), Some(b)) => {
                let base = self.cost.get(i).copied().unwrap_or(0.0)
                    + self.cost.get(j).copied().unwrap_or(0.0);
                merged_cost(a, b) - base
            }
            _ => f64::INFINITY,
        }
    }

    /// Merges cluster `j` into `i`.
    fn merge(&mut self, i: usize, j: usize) {
        let taken = self.hists.get_mut(j).map_or_else(Vec::new, core::mem::take);
        if let Some(h) = self.hists.get_mut(i) {
            add_into(h, &taken);
            let c = tree_estimate(h);
            if let Some(slot) = self.cost.get_mut(i) {
                *slot = c;
            }
        }
        if let Some(a) = self.alive.get_mut(j) {
            *a = false;
        }
        if let Some(c) = self.cost.get_mut(j) {
            *c = 0.0;
        }
        for c in &mut self.of_item {
            if *c == j {
                *c = i;
            }
        }
    }

    fn total(&self) -> f64 {
        self.cost.iter().sum()
    }
}

/// Pairwise merge deltas, kept up to date as clusters merge.
struct PairTable {
    n: usize,
    delta: Vec<f64>,
}

impl PairTable {
    fn new(pool: &Pool) -> Self {
        let n = pool.hists.len();
        let mut delta = vec![f64::INFINITY; n.saturating_mul(n)];
        for (i, row) in delta.chunks_exact_mut(n.max(1)).enumerate() {
            for (j, d) in row.iter_mut().enumerate().skip(i.saturating_add(1)) {
                *d = pool.delta(i, j);
            }
        }
        Self { n, delta }
    }

    /// The cheapest live pair (dead clusters have infinite deltas).
    fn best(&self) -> Option<(usize, usize, f64)> {
        self.delta
            .chunks_exact(self.n.max(1))
            .enumerate()
            .filter_map(|(i, row)| {
                row.iter()
                    .enumerate()
                    .skip(i.saturating_add(1))
                    .min_by(|a, b| a.1.total_cmp(b.1))
                    .map(|(j, &d)| (i, j, d))
            })
            .filter(|x| x.2.is_finite())
            .min_by(|a, b| a.2.total_cmp(&b.2))
    }

    /// Recomputes the deltas of cluster `i` (infinite if `i` is dead).
    fn update(&mut self, pool: &Pool, i: usize) {
        let alive = |x: usize| pool.alive.get(x).copied().unwrap_or(false);
        for j in 0..self.n {
            let live = alive(i) && alive(j);
            let d = if live && j != i {
                pool.delta(i, j)
            } else {
                f64::INFINITY
            };
            let (a, b) = (i.min(j), i.max(j));
            if let Some(slot) = self
                .delta
                .get_mut(a.saturating_mul(self.n).saturating_add(b))
            {
                *slot = d;
            }
        }
    }
}

/// Greedy agglomerative merging of `hists` (one per item). Returns the
/// cluster of every item, numbered `0..k`.
///
/// `score` maps an item partition to a context map cost; it is used only
/// when `rule.map_aware` is set.
pub(super) fn merge_greedy<F>(hists: Vec<Vec<u32>>, rule: MergeRule, score: F) -> Vec<usize>
where
    F: Fn(&[usize]) -> f64,
{
    let mut pool = Pool::new(hists);
    let mut table = PairTable::new(&pool);
    let mut best_total = f64::INFINITY;
    let mut best: Vec<usize> = pool.of_item.clone();
    loop {
        let count = pool.alive_count();
        let forced = count > rule.max_clusters;
        let total = if rule.map_aware {
            pool.total() + score(&pool.of_item)
        } else {
            pool.total()
        };
        if !forced && total < best_total {
            best_total = total;
            best.clone_from(&pool.of_item);
        }
        let Some((i, j, d)) = table.best() else {
            break;
        };
        if !forced && d >= 0.0 && !rule.map_aware {
            break;
        }
        pool.merge(i, j);
        table.update(&pool, i);
        table.update(&pool, j);
    }
    if best_total.is_infinite() {
        best.clone_from(&pool.of_item);
    }
    dense_labels(&best)
}

/// Relabels cluster ids to `0..k` in first-occurrence order.
fn dense_labels(of_item: &[usize]) -> Vec<usize> {
    let mut map: Vec<Option<usize>> = vec![None; of_item.len()];
    let mut next = 0usize;
    of_item
        .iter()
        .map(|&c| match map.get_mut(c) {
            Some(Some(v)) => *v,
            Some(slot) => {
                let v = next;
                *slot = Some(v);
                next = next.saturating_add(1);
                v
            }
            None => 0,
        })
        .collect()
}

/// Merges the current trees of `assign` greedily (see [`merge_greedy`]),
/// scoring with the real context map when `rule.map_aware`. Returns the new tree count.
pub(super) fn merge_trees(units: &Units, assign: &mut [u8], rule: MergeRule) -> usize {
    let trees = compact(assign);
    let hists = tree_hists(units, assign, trees);
    let before: Vec<u8> = assign.to_vec();
    let score = |of_tree: &[usize]| -> f64 {
        let map: Vec<u8> = before
            .iter()
            .map(|&t| {
                let c = of_tree.get(usize::from(t)).copied().unwrap_or(0);
                u8::try_from(c).unwrap_or(u8::MAX)
            })
            .collect();
        let mut m = map;
        let k = compact(&mut m);
        super::cost::f64_of(context_map_bits(&m, k))
    };
    let labels = merge_greedy(hists, rule, score);
    for a in assign.iter_mut() {
        let c = labels.get(usize::from(*a)).copied().unwrap_or(0);
        *a = u8::try_from(c).unwrap_or(u8::MAX);
    }
    compact(assign)
}

/// Clusters units from scratch: batches of `batch` units merge while it
/// pays, then survivors merge globally down to at most `max_clusters`.
///
/// Batching stops once at most `global` clusters remain (more global
/// merging is slower but better).
pub(super) fn from_scratch(units: &Units, batch: usize, global: usize, rule: MergeRule) -> Vec<u8> {
    let n = units.len();
    let mut members: Vec<Vec<usize>> = (0..n)
        .filter(|&u| !units.is_empty_unit(u))
        .map(|u| vec![u])
        .collect();
    let batch = batch.max(4);
    let mut stalled = false;
    while members.len() > global.max(256) {
        let before = members.len();
        let local = MergeRule {
            max_clusters: if stalled { batch / 2 } else { usize::MAX },
            map_aware: false,
        };
        let mut next: Vec<Vec<usize>> = Vec::new();
        for chunk in members.chunks(batch) {
            next.extend(merge_group(units, chunk, local));
        }
        members = next;
        stalled = members.len().saturating_mul(10) > before.saturating_mul(9);
    }
    let mut assign = vec![0u8; n];
    let final_groups = merge_group(units, &members, rule);
    for (c, group) in final_groups.iter().enumerate() {
        for &u in group {
            if let Some(a) = assign.get_mut(u) {
                *a = u8::try_from(c).unwrap_or(u8::MAX);
            }
        }
    }
    fill_empty(units, &mut assign);
    compact(&mut assign);
    assign
}

/// Merges a group of clusters (each a list of units); returns the merged groups.
fn merge_group(units: &Units, groups: &[Vec<usize>], rule: MergeRule) -> Vec<Vec<usize>> {
    let hists: Vec<Vec<u32>> = groups
        .iter()
        .map(|g| {
            let mut h = vec![0u32; units.alphabet];
            for &u in g {
                add_into(&mut h, units.row(u));
            }
            h
        })
        .collect();
    let labels = merge_greedy(hists, rule, |_| 0.0);
    let k = labels
        .iter()
        .copied()
        .max()
        .map_or(0, |m| m.saturating_add(1));
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); k];
    for (g, &l) in groups.iter().zip(&labels) {
        if let Some(o) = out.get_mut(l) {
            o.extend_from_slice(g);
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    fn units(rows: &[[u32; 4]]) -> Units {
        Units {
            counts: rows.iter().flatten().copied().collect(),
            alphabet: 4,
        }
    }

    #[test]
    fn refine_moves_units() {
        let u = units(&[[50, 0, 0, 1], [0, 0, 60, 1], [40, 0, 0, 2], [0, 0, 0, 0]]);
        let mut assign = vec![0, 0, 1, 1];
        let k = refine(&u, &mut assign, 10);
        assert_eq!(k, 2);
        assert_eq!(assign[0], assign[2]);
        assert_ne!(assign[0], assign[1]);
        // The empty unit follows its predecessor.
        assert_eq!(assign[3], assign[2]);
    }

    #[test]
    fn merging() {
        let u = units(&[[50, 50, 0, 0], [52, 48, 0, 0], [0, 0, 70, 30], [0, 0, 0, 0]]);
        let rule = MergeRule {
            max_clusters: 256,
            map_aware: true,
        };
        let a = from_scratch(&u, 64, 256, rule);
        assert_eq!(a[0], a[1]);
        assert_ne!(a[0], a[2]);
        let mut b = vec![0, 1, 2, 2];
        let k = merge_trees(&u, &mut b, rule);
        assert_eq!(k, 2);
        let forced = MergeRule {
            max_clusters: 1,
            map_aware: false,
        };
        assert_eq!(merge_trees(&u, &mut b, forced), 1);
    }
}

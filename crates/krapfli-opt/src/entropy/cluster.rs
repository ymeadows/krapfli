//! Histogram clustering: assigning units (block type and context pairs) to
//! prefix code trees.
//!
//! Two moves are used: Lloyd-style reassignment of every unit to the tree
//! that codes it most cheaply (iterated to a fixed point), and greedy
//! agglomerative merging of trees by estimated cost, optionally continuing
//! past the point where merges stop paying for themselves to account for
//! the context map, whose cost falls with fewer trees.

use super::cost::{bit_table, context_map_bits};
use super::kernel::{Sparse, dot_below};
use super::merge::add_into;
pub(super) use super::merge::{MergeRule, merge_greedy};
use crate::checked;
use crate::types::Error;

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
}

/// Histograms of the trees of `assign` (`trees` rows).
pub(super) fn tree_hists(
    units: &Units,
    assign: &[u8],
    trees: usize,
) -> Result<Vec<Vec<u32>>, Error> {
    let mut out = checked::filled(trees.max(1), checked::filled(units.alphabet, 0u32)?)?;
    for (u, &t) in assign.iter().enumerate() {
        if let Some(h) = out.get_mut(usize::from(t)) {
            add_into(h, units.row(u));
        }
    }
    Ok(out)
}

/// Renumbers trees in first-occurrence order and drops unused ones; returns the tree count.
pub(super) fn compact(assign: &mut [u8]) -> usize {
    let (n, _) = super::split::renumber(assign);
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
fn reassign_pass(
    units: &Units,
    sparse: &Sparse,
    assign: &mut [u8],
    trees: usize,
) -> Result<bool, Error> {
    let hists = tree_hists(units, assign, trees)?;
    let a = units.alphabet.max(1);
    let mut tables = checked::filled(trees.saturating_mul(a), 0.0f64)?;
    for (h, out) in hists.iter().zip(checked::chunks_exact_mut(&mut tables, a)) {
        bit_table(h, out);
    }
    let mut moved = false;
    for (u, slot) in assign.iter_mut().enumerate() {
        let (syms, counts) = sparse.row(u);
        if syms.is_empty() {
            continue;
        }
        let current = usize::from(*slot);
        let mut best = (current, f64::INFINITY);
        if let Some(t) = checked::chunks_exact(&tables, a).nth(current) {
            best.1 = dot_below(syms, counts, t, f64::INFINITY).unwrap_or(f64::INFINITY);
        }
        // Costs are sums of non-negative terms, so a partial sum past the
        // incumbent ends a candidate early with the same outcome.
        for (t, table) in checked::chunks_exact(&tables, a).enumerate() {
            if t == current {
                continue;
            }
            if let Some(c) = dot_below(syms, counts, table, best.1 - 1e-9) {
                best = (t, c);
            }
        }
        if best.0 != current {
            *slot = u8::try_from(best.0).unwrap_or(*slot);
            moved = true;
        }
    }
    Ok(moved)
}

/// Reassigns units to their cheapest trees until nothing moves (at most
/// `iters` passes). Returns the tree count after compaction.
pub(super) fn refine(units: &Units, assign: &mut [u8], iters: usize) -> Result<usize, Error> {
    let mut trees = compact(assign);
    let sparse = Sparse::of(&units.counts, units.alphabet);
    for _ in 0..iters {
        if !reassign_pass(units, &sparse, assign, trees)? {
            break;
        }
        trees = compact(assign);
    }
    fill_empty(units, assign);
    Ok(compact(assign))
}

/// Merges the current trees of `assign` greedily (see [`merge_greedy`]),
/// scoring with the real context map when `rule.map_aware`. Returns the new tree count.
pub(super) fn merge_trees(
    units: &Units,
    assign: &mut [u8],
    rule: MergeRule,
) -> Result<usize, Error> {
    let trees = compact(assign);
    let hists = tree_hists(units, assign, trees)?;
    let before: Vec<u8> = assign.to_vec();
    let score = |of_tree: &[usize]| -> Result<f64, Error> {
        let map: Vec<u8> = before
            .iter()
            .map(|&t| {
                let c = of_tree.get(usize::from(t)).copied().unwrap_or(0);
                u8::try_from(c).unwrap_or(u8::MAX)
            })
            .collect();
        let mut m = map;
        let k = compact(&mut m);
        Ok(super::cost::f64_of(context_map_bits(&m, k)?))
    };
    let labels = merge_greedy(hists, rule, score)?;
    for a in assign.iter_mut() {
        let c = labels.get(usize::from(*a)).copied().unwrap_or(0);
        *a = u8::try_from(c).unwrap_or(u8::MAX);
    }
    Ok(compact(assign))
}

/// Clusters units from scratch: batches of `batch` units merge while it
/// pays, then survivors merge globally down to at most `max_clusters`.
///
/// Batching stops once at most `global` clusters remain (more global
/// merging is slower but better).
pub(super) fn from_scratch(
    units: &Units,
    batch: usize,
    global: usize,
    rule: MergeRule,
) -> Result<Vec<u8>, Error> {
    let n = units.len();
    let mut members: Vec<Vec<usize>> = (0..n)
        .filter(|&u| !units.is_empty_unit(u))
        .map(|u| Vec::from([u]))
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
        for chunk in checked::chunks(&members, batch) {
            next.extend(merge_group(units, chunk, local)?);
        }
        members = next;
        stalled = members.len().saturating_mul(10) > before.saturating_mul(9);
    }
    let mut assign = checked::filled(n, 0u8)?;
    let final_groups = merge_group(units, &members, rule)?;
    for (c, group) in final_groups.iter().enumerate() {
        for &u in group {
            if let Some(a) = assign.get_mut(u) {
                *a = u8::try_from(c).unwrap_or(u8::MAX);
            }
        }
    }
    fill_empty(units, &mut assign);
    compact(&mut assign);
    Ok(assign)
}

/// Merges a group of clusters (each a list of units); returns the merged groups.
fn merge_group(
    units: &Units,
    groups: &[Vec<usize>],
    rule: MergeRule,
) -> Result<Vec<Vec<usize>>, Error> {
    let hists: Vec<Vec<u32>> = groups
        .iter()
        .map(|g| {
            let mut h = checked::filled(units.alphabet, 0u32)?;
            for &u in g {
                add_into(&mut h, units.row(u));
            }
            Ok(h)
        })
        .collect::<Result<_, Error>>()?;
    let labels = merge_greedy(hists, rule, |_| Ok(0.0))?;
    let k = labels
        .iter()
        .copied()
        .max()
        .map_or(0, |m| m.saturating_add(1));
    let mut out: Vec<Vec<usize>> = checked::filled(k, Vec::new())?;
    for (g, &l) in groups.iter().zip(&labels) {
        if let Some(o) = out.get_mut(l) {
            o.extend_from_slice(g);
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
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
        let k = refine(&u, &mut assign, 10).unwrap();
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
        let a = from_scratch(&u, 64, 256, rule).unwrap();
        assert_eq!(a[0], a[1]);
        assert_ne!(a[0], a[2]);
        let mut b = vec![0, 1, 2, 2];
        let k = merge_trees(&u, &mut b, rule).unwrap();
        assert_eq!(k, 2);
        let forced = MergeRule {
            max_clusters: 1,
            map_aware: false,
        };
        assert_eq!(merge_trees(&u, &mut b, forced).unwrap(), 1);
    }
}

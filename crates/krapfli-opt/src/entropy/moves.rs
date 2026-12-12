//! Local search over unit-to-tree assignments: a unit moves to another tree
//! when the estimated total cost of the two trees (entropy plus definition)
//! falls. Unlike Lloyd reassignment this sees header costs and the effect
//! of removing the unit from its own tree.

use super::cluster::{Units, compact, fill_empty, tree_hists};
use super::cost::{f64_of, header_estimate_iter};
use krapfli::tables::alphabet_bits;

/// Running statistics of one tree.
struct Tree {
    hist: Vec<u32>,
    total: u64,
    /// Sum of `h * log2(h)`.
    slog: f64,
    header: f64,
    /// Number of used symbols.
    used: usize,
    cost: f64,
}

/// Estimated definition bits per used symbol of a large tree.
const SYMBOL_HEADER_BITS: f64 = 5.0;

/// Size of the `n * log2(n)` lookup table.
const XLOG_TABLE: usize = 1 << 16;

fn xlog_table() -> &'static [f64] {
    static TABLE: std::sync::OnceLock<Vec<f64>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        (0..XLOG_TABLE)
            .map(|n| {
                let f = super::cost::f64_of_usize(n);
                if n == 0 { 0.0 } else { f * f.log2() }
            })
            .collect()
    })
}

/// `x * log2(x)` (0 for 0).
fn xlog(x: u64) -> f64 {
    if let Some(&v) = usize::try_from(x).ok().and_then(|i| xlog_table().get(i)) {
        return v;
    }
    let f = f64_of(x);
    f * f.log2()
}

fn cost_of(total: u64, slog: f64, header: f64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    header + (xlog(total) - slog).max(0.0) * 1.003
}

impl Tree {
    fn new(hist: Vec<u32>) -> Self {
        let total = hist.iter().map(|&c| u64::from(c)).sum();
        let slog = hist.iter().map(|&c| xlog(u64::from(c))).sum();
        let header = header_estimate_iter(hist.iter().copied(), hist.len());
        let used = hist.iter().filter(|&&c| c != 0).count();
        Self {
            cost: cost_of(total, slog, header),
            hist,
            total,
            slog,
            header,
            used,
        }
    }

    /// Cost of this tree with `row` added (`add`) or removed.
    fn cost_with(&self, sparse: &[(usize, u32)], add: bool) -> f64 {
        let mut slog = self.slog;
        let mut moved = 0u64;
        let mut appeared = 0i32;
        let mut vanished = 0i32;
        for &(s, c) in sparse {
            let h = u64::from(self.hist.get(s).copied().unwrap_or(0));
            let c = u64::from(c);
            let new = if add {
                h.saturating_add(c)
            } else {
                h.saturating_sub(c)
            };
            appeared = appeared.saturating_add(i32::from(h == 0 && new != 0));
            vanished = vanished.saturating_add(i32::from(h != 0 && new == 0));
            slog += xlog(new) - xlog(h);
            moved = moved.saturating_add(c);
        }
        let total = if add {
            self.total.saturating_add(moved)
        } else {
            self.total.saturating_sub(moved)
        };
        if appeared == 0 && vanished == 0 {
            return cost_of(total, slog, self.header);
        }
        let used = i32::try_from(self.used).unwrap_or(i32::MAX);
        let used_after = used.saturating_add(appeared).saturating_sub(vanished);
        let header = if used_after <= 4 {
            let width = f64::from(alphabet_bits(u32::try_from(self.hist.len()).unwrap_or(0)));
            4.0 + f64::from(used_after.max(1)) * width + if used_after == 4 { 1.0 } else { 0.0 }
        } else if used <= 4 {
            16.0 + f64::from(used_after) * SYMBOL_HEADER_BITS
        } else {
            // Each coded symbol costs about its length code plus a share of a zero run.
            self.header + f64::from(appeared.saturating_sub(vanished)) * SYMBOL_HEADER_BITS
        };
        cost_of(total, slog, header)
    }

    fn apply(&mut self, row: &[u32], add: bool) {
        for (h, &c) in self.hist.iter_mut().zip(row) {
            *h = if add {
                h.saturating_add(c)
            } else {
                h.saturating_sub(c)
            };
        }
        *self = Self::new(core::mem::take(&mut self.hist));
    }
}

/// Moves units between trees while the estimated cost falls (at most
/// `passes` passes over all units). Returns the tree count after compaction.
pub(super) fn local_search(units: &Units, assign: &mut [u8], passes: usize) -> usize {
    let trees = compact(assign);
    let mut state: Vec<Tree> = tree_hists(units, assign, trees)
        .into_iter()
        .map(Tree::new)
        .collect();
    for _ in 0..passes {
        let mut moved = false;
        for (u, slot) in assign.iter_mut().enumerate() {
            moved |= try_move(units, u, slot, &mut state);
        }
        if !moved {
            break;
        }
    }
    fill_empty(units, assign);
    compact(assign)
}

/// Moves unit `u` to the tree that lowers the cost most, if any.
fn try_move(units: &Units, u: usize, slot: &mut u8, state: &mut [Tree]) -> bool {
    let row = units.row(u);
    let sparse: Vec<(usize, u32)> = row
        .iter()
        .enumerate()
        .filter(|&(_, &c)| c != 0)
        .map(|(s, &c)| (s, c))
        .collect();
    if sparse.is_empty() {
        return false;
    }
    let from = usize::from(*slot);
    let Some(own) = state.get(from) else {
        return false;
    };
    let removal = own.cost_with(&sparse, false) - own.cost;
    let mut best = (from, -1e-6);
    for (t, tree) in state.iter().enumerate() {
        if t == from || tree.total == 0 {
            continue;
        }
        let d = removal + tree.cost_with(&sparse, true) - tree.cost;
        if d < best.1 {
            best = (t, d);
        }
    }
    if best.0 == from {
        return false;
    }
    if let Some(t) = state.get_mut(from) {
        t.apply(row, false);
    }
    if let Some(t) = state.get_mut(best.0) {
        t.apply(row, true);
    }
    *slot = u8::try_from(best.0).unwrap_or(*slot);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_to_matching_tree() {
        let u = Units {
            counts: vec![50, 1, 0, 0, 0, 0, 40, 30, 45, 2, 0, 0],
            alphabet: 4,
        };
        // Unit 2 resembles unit 0 but starts with unit 1.
        let mut assign = vec![0, 1, 1];
        local_search(&u, &mut assign, 5);
        assert_eq!(assign[0], assign[2]);
    }
}

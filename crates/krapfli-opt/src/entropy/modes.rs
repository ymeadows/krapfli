//! Literal context mode choice, independently per block type.
//!
//! For each block type and each of the four modes, the type's literals are
//! binned by context; every context is priced as the cheaper of coding it
//! with the best existing tree and coding it with a tree of its own (entropy
//! plus an estimated definition). The cheapest mode wins, and the type's
//! context map row is pointed at the best existing trees for that mode.

use super::cost::{entropy_bits, header_estimate};
use super::engine::{Ctx, Layout, Source, tables, tree_count, unit_hists};
use super::kernel::dot_below;
use super::streams::FREE;
use crate::types::Error;

/// Literal positions grouped by block type.
fn positions_by_type(types: &[u8], num_types: usize) -> Vec<Vec<u32>> {
    let mut out: Vec<Vec<u32>> = vec![Vec::new(); num_types.max(1)];
    for (i, &t) in types.iter().enumerate() {
        if let (Some(v), Ok(i)) = (out.get_mut(usize::from(t)), u32::try_from(i)) {
            v.push(i);
        }
    }
    out
}

/// Price and best existing tree of every context of one (type, mode).
struct ModeScore {
    cost: f64,
    row: [u8; 64],
}

/// Cost of a sparse histogram under each tree table; returns (best tree,
/// its cost). Costs are sums of non-negative terms, so a candidate whose
/// partial sum reaches the incumbent is dropped early (same outcome).
fn best_tree(syms: &[u32], counts: &[u32], table: &[f64], alphabet: usize) -> (usize, f64) {
    let mut best = (0usize, f64::INFINITY);
    for (t, tab) in table.chunks_exact(alphabet.max(1)).enumerate() {
        if let Some(c) = dot_below(syms, counts, tab, best.1) {
            best = (t, c);
        }
    }
    best
}

fn score_mode(src: &Source<'_>, ctx: &[u8], positions: &[u32], table: &[f64]) -> ModeScore {
    let a = src.alphabet;
    let mut hist = vec![0u32; a.saturating_mul(64)];
    for &p in positions {
        let i = usize::try_from(p).unwrap_or(usize::MAX);
        let sym = src.symbols.get(i).copied().unwrap_or(FREE);
        let c = usize::from(ctx.get(i).copied().unwrap_or(0));
        if let Some(x) = hist.get_mut(c.saturating_mul(a).saturating_add(usize::from(sym))) {
            *x = x.saturating_add(1);
        }
    }
    let mut score = ModeScore {
        cost: 0.0,
        row: [0u8; 64],
    };
    let (mut syms, mut counts) = (Vec::new(), Vec::new());
    for (c, h) in hist.chunks_exact(a.max(1)).enumerate() {
        syms.clear();
        counts.clear();
        for (s, &n) in h.iter().enumerate() {
            if n != 0 {
                syms.push(u32::try_from(s).unwrap_or(u32::MAX));
                counts.push(n);
            }
        }
        if syms.is_empty() {
            continue;
        }
        let (tree, shared) = best_tree(&syms, &counts, table, a);
        let own = entropy_bits(h) + header_estimate(h);
        score.cost += shared.min(own);
        if let Some(r) = score.row.get_mut(c) {
            *r = u8::try_from(tree).unwrap_or(0);
        }
    }
    score
}

/// Chooses the context mode of every literal block type. Returns whether a mode changed.
///
/// # Errors
/// [`Error::AllocationFailed`] if histograms cannot be allocated.
pub(super) fn choose(src: &Source<'_>, layout: &mut Layout) -> Result<bool, Error> {
    let Ctx::Modes(ctxs) = src.ctx else {
        return Ok(false);
    };
    let units = unit_hists(src, layout)?;
    let table = tables(&units, &layout.map);
    debug_assert!(tree_count(&layout.map) > 0);
    let groups = positions_by_type(&layout.types, layout.num_types);
    let mut changed = false;
    for (t, positions) in groups.iter().enumerate() {
        let current = layout.modes.get(t).copied().unwrap_or(0);
        let scores: Vec<ModeScore> = ctxs
            .iter()
            .map(|ctx| score_mode(src, ctx, positions, &table))
            .collect();
        let cur_cost = scores
            .get(usize::from(current))
            .map_or(f64::INFINITY, |s| s.cost);
        let Some((m, best)) = scores
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))
        else {
            continue;
        };
        if best.cost < cur_cost - 1.0 {
            changed = true;
            set_row(layout, t, u8::try_from(m).unwrap_or(0), &best.row);
        }
    }
    Ok(changed)
}

fn set_row(layout: &mut Layout, t: usize, mode: u8, row: &[u8; 64]) {
    if let Some(slot) = layout.modes.get_mut(t) {
        *slot = mode;
    }
    let start = t.saturating_mul(64);
    if let Some(dst) = layout.map.get_mut(start..start.saturating_add(64)) {
        dst.copy_from_slice(row);
    }
}

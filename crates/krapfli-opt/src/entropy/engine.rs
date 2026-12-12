//! The generic optimizer of one symbol category: a stream of symbols with
//! per-symbol contexts, a block split, and a map from (block type, context)
//! to prefix code trees.
//!
//! Literals use 64 contexts that depend on each block type's context mode,
//! distances 4 fixed contexts, and commands a single context with one tree
//! per block type (no map). The optimizer alternates re-clustering of the
//! map, re-splitting by dynamic programming with the current trees, and
//! (for literals) context mode choice, and keeps the best layout under a
//! near-exact cost.

use super::cluster::{self, MergeRule, Units};
use super::cost::{bit_table, context_map_bits, f64_of, switch_bits, tree_exact};
use super::plan::{Pass, Passes};
use super::split::{renumber, runs, viterbi};
use super::streams::FREE;
use crate::types::Error;

/// Contexts of the symbols of a category.
#[derive(Debug, Clone, Copy)]
pub(super) enum Ctx<'a> {
    /// One context, one tree per block type, no context map.
    None,
    /// Four contexts given per symbol (distances).
    Fixed(&'a [u8]),
    /// 64 contexts per symbol under each of the four context modes (literals).
    Modes(&'a [Vec<u8>; 4]),
}

/// A symbol category.
#[derive(Debug, Clone, Copy)]
pub(super) struct Source<'a> {
    /// Symbols ([`FREE`] costs nothing).
    pub(super) symbols: &'a [u16],
    /// Symbol contexts.
    pub(super) ctx: Ctx<'a>,
    /// Alphabet size.
    pub(super) alphabet: usize,
}

impl Source<'_> {
    /// Contexts per block type.
    pub(super) fn contexts(&self) -> usize {
        match self.ctx {
            Ctx::None => 1,
            Ctx::Fixed(_) => 4,
            Ctx::Modes(_) => 64,
        }
    }

    fn has_map(&self) -> bool {
        !matches!(self.ctx, Ctx::None)
    }

    /// Context of symbol `i` in a block type with context mode index `mode`.
    fn ctx_at(&self, i: usize, mode: u8) -> usize {
        let v = match self.ctx {
            Ctx::None => return 0,
            Ctx::Fixed(v) => v,
            Ctx::Modes(m) => m.get(usize::from(mode)).map_or(&[][..], Vec::as_slice),
        };
        usize::from(v.get(i).copied().unwrap_or(0))
    }
}

/// A block split plus context modes and context map of one category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Layout {
    /// Block type of every symbol (first-occurrence numbering).
    pub(super) types: Vec<u8>,
    /// Number of block types.
    pub(super) num_types: usize,
    /// Context mode index of every block type (literals only, else zeros).
    pub(super) modes: Vec<u8>,
    /// Tree of every (block type, context) unit; identity for commands.
    pub(super) map: Vec<u8>,
}

/// Work parameters of [`optimize`].
#[derive(Debug, Clone, Copy)]
pub(super) struct Config {
    /// Rounds of mode choice, re-clustering, and re-splitting.
    pub(super) rounds: usize,
    /// Lloyd passes per re-clustering.
    pub(super) refine_iters: usize,
    /// Local search passes per re-clustering.
    pub(super) move_passes: usize,
    /// Switch cost of the re-splitting dynamic program, in bits.
    pub(super) switch: f64,
    /// Merge trees scoring with the context map cost.
    pub(super) map_aware: bool,
    /// Enabled sub-passes ([`Pass::Modes`] applies to literals only).
    pub(super) passes: Passes,
    /// Batch size of from-scratch clustering.
    pub(super) batch: usize,
    /// Cluster count below which from-scratch clustering merges globally.
    pub(super) global: usize,
}

/// Number of trees of a map.
pub(super) fn tree_count(map: &[u8]) -> usize {
    map.iter()
        .copied()
        .max()
        .map_or(1, |m| usize::from(m).saturating_add(1))
}

/// Unit histograms (one per block type and context).
pub(super) fn unit_hists(src: &Source<'_>, layout: &Layout) -> Result<Units, Error> {
    let c = src.contexts();
    let n = layout
        .num_types
        .saturating_mul(c)
        .saturating_mul(src.alphabet);
    let mut counts: Vec<u32> = Vec::new();
    counts
        .try_reserve_exact(n)
        .map_err(|_| Error::AllocationFailed)?;
    counts.resize(n, 0);
    for (i, (&sym, &t)) in src.symbols.iter().zip(&layout.types).enumerate() {
        if sym == FREE {
            continue;
        }
        let mode = layout.modes.get(usize::from(t)).copied().unwrap_or(0);
        let unit = usize::from(t)
            .saturating_mul(c)
            .saturating_add(src.ctx_at(i, mode));
        let at = unit
            .saturating_mul(src.alphabet)
            .saturating_add(usize::from(sym));
        if let Some(x) = counts.get_mut(at) {
            *x = x.saturating_add(1);
        }
    }
    Ok(Units {
        counts,
        alphabet: src.alphabet,
    })
}

/// Near-exact bits of a layout: trees, context map, block switches, modes.
pub(super) fn evaluate(src: &Source<'_>, layout: &Layout) -> Result<f64, Error> {
    let units = unit_hists(src, layout)?;
    let trees = tree_count(&layout.map);
    let mut bits = 0u64;
    for h in cluster::tree_hists(&units, &layout.map, trees) {
        if h.iter().any(|&x| x != 0) {
            bits = bits.saturating_add(tree_exact(&h)?);
        }
    }
    if src.has_map() {
        bits = bits.saturating_add(context_map_bits(&layout.map, trees));
    }
    bits = bits.saturating_add(switch_bits(&runs(&layout.types), layout.num_types)?);
    if matches!(src.ctx, Ctx::Modes(_)) {
        let n = u64::try_from(layout.num_types).unwrap_or(256);
        bits = bits.saturating_add(n.saturating_mul(2));
    }
    Ok(f64_of(bits))
}

/// Re-clusters the context map (or merges command block types).
pub(super) fn recluster(
    src: &Source<'_>,
    layout: &mut Layout,
    cfg: &Config,
    scratch: bool,
) -> Result<(), Error> {
    let units = unit_hists(src, layout)?;
    let rule = MergeRule {
        max_clusters: 256,
        map_aware: cfg.map_aware,
    };
    let mut assign = if scratch {
        cluster::from_scratch(&units, cfg.batch, cfg.global, rule)
    } else {
        layout.map.clone()
    };
    cluster::refine(&units, &mut assign, cfg.refine_iters);
    super::moves::local_search(&units, &mut assign, cfg.move_passes);
    cluster::merge_trees(&units, &mut assign, rule);
    cluster::refine(&units, &mut assign, cfg.refine_iters);
    super::moves::local_search(&units, &mut assign, cfg.move_passes);
    if src.has_map() {
        layout.map = assign;
        return Ok(());
    }
    // Commands: block types that share a tree become one block type.
    for t in &mut layout.types {
        *t = assign.get(usize::from(*t)).copied().unwrap_or(0);
    }
    let trees = tree_count(&assign);
    layout.num_types = trees;
    layout.map = (0..trees)
        .map(|t| u8::try_from(t).unwrap_or(u8::MAX))
        .collect();
    layout.modes = vec![0; trees];
    normalize(layout);
    Ok(())
}

/// Renumbers block types in first-occurrence order, dropping unused types
/// and reordering map rows and modes accordingly; renumbers trees too.
pub(super) fn normalize(layout: &mut Layout) {
    let c = layout
        .map
        .len()
        .checked_div(layout.num_types.max(1))
        .unwrap_or(1)
        .max(1);
    let (n, perm) = renumber(&mut layout.types, 256);
    let mut map = vec![0u8; n.saturating_mul(c)];
    let mut modes = vec![0u8; n];
    for (old, new) in perm.iter().enumerate() {
        let Some(new) = new.map(usize::from) else {
            continue;
        };
        let src = layout
            .map
            .get(old.saturating_mul(c)..old.saturating_add(1).saturating_mul(c));
        let dst = map.get_mut(new.saturating_mul(c)..new.saturating_add(1).saturating_mul(c));
        if let (Some(s), Some(d)) = (src, dst) {
            d.copy_from_slice(s);
        }
        if let (Some(m), Some(d)) = (layout.modes.get(old), modes.get_mut(new)) {
            *d = *m;
        }
    }
    layout.num_types = n;
    layout.modes = modes;
    layout.map = map;
    cluster::compact(&mut layout.map);
}

/// Per-tree `-log2 p` tables, flattened.
pub(super) fn tables(units: &Units, map: &[u8]) -> Vec<f64> {
    let trees = tree_count(map);
    let a = units.alphabet.max(1);
    let mut out = vec![0.0f64; trees.saturating_mul(a)];
    for (h, o) in cluster::tree_hists(units, map, trees)
        .iter()
        .zip(out.chunks_exact_mut(a))
    {
        bit_table(h, o);
    }
    out
}

/// Re-splits blocks with the current trees and a switch cost of `switch` bits.
/// Returns whether the split changed.
pub(super) fn resplit(src: &Source<'_>, layout: &mut Layout, switch: f64) -> Result<bool, Error> {
    let units = unit_hists(src, layout)?;
    let table = tables(&units, &layout.map);
    let c = src.contexts();
    let a = src.alphabet;
    let offsets: Vec<usize> = layout
        .map
        .iter()
        .map(|&tree| usize::from(tree).saturating_mul(a))
        .collect();
    let modes = layout.modes.clone();
    let cost = |i: usize, t: usize| -> f64 {
        let sym = src.symbols.get(i).copied().unwrap_or(FREE);
        if sym == FREE {
            return 0.0;
        }
        let mode = modes.get(t).copied().unwrap_or(0);
        let unit = t.saturating_mul(c).saturating_add(src.ctx_at(i, mode));
        let off = offsets.get(unit).copied().unwrap_or(0);
        table
            .get(off.saturating_add(usize::from(sym)))
            .copied()
            .unwrap_or(0.0)
    };
    let Some(types) = viterbi(src.symbols.len(), layout.num_types, switch, cost)? else {
        return Ok(false);
    };
    if types == layout.types {
        return Ok(false);
    }
    layout.types = types;
    normalize(layout);
    Ok(true)
}

/// Optimizes `layout` in place; returns its near-exact cost.
pub(super) fn optimize(src: &Source<'_>, layout: &mut Layout, cfg: &Config) -> Result<f64, Error> {
    let mut best_cost = evaluate(src, layout)?;
    let mut best = layout.clone();
    for round in 0..cfg.rounds {
        let before = best_cost;
        let changed = cfg.passes.has(Pass::Modes) && super::modes::choose(src, layout)?;
        if cfg.passes.has(Pass::Scratch) && (round == 0 || changed) {
            let mut fresh = layout.clone();
            recluster(src, &mut fresh, cfg, true)?;
            consider(src, &fresh, &mut best, &mut best_cost)?;
        }
        recluster(src, layout, cfg, false)?;
        consider(src, layout, &mut best, &mut best_cost)?;
        if best_cost < evaluate(src, layout)? {
            layout.clone_from(&best);
        }
        if cfg.passes.has(Pass::Resplit) && resplit(src, layout, cfg.switch)? {
            recluster(src, layout, cfg, false)?;
            consider(src, layout, &mut best, &mut best_cost)?;
        }
        if best_cost >= before - 0.5 {
            break;
        }
        layout.clone_from(&best);
    }
    layout.clone_from(&best);
    Ok(best_cost)
}

/// Keeps `layout` as the best if it is cheaper.
fn consider(
    src: &Source<'_>,
    layout: &Layout,
    best: &mut Layout,
    best_cost: &mut f64,
) -> Result<(), Error> {
    let c = evaluate(src, layout)?;
    if c < *best_cost {
        *best_cost = c;
        best.clone_from(layout);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects)]
mod tests {
    use super::*;

    #[test]
    fn normalize_reorders_rows() {
        let mut l = Layout {
            types: vec![2, 2, 0, 0],
            num_types: 3,
            modes: vec![1, 0, 3],
            map: vec![5, 5, 9, 9, 7, 7, 4, 4, 1, 1, 2, 2],
        };
        normalize(&mut l);
        assert_eq!(l.types, vec![0, 0, 1, 1]);
        assert_eq!(l.num_types, 2);
        assert_eq!(l.modes, vec![3, 1]);
        // Rows of old types 2 and 0, trees renumbered by first occurrence.
        assert_eq!(l.map, vec![0, 0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn commands_merge_types() {
        let symbols: Vec<u16> = (0..200).map(|i| if i % 2 == 0 { 3 } else { 9 }).collect();
        let src = Source {
            symbols: &symbols,
            ctx: Ctx::None,
            alphabet: 704,
        };
        // Two block types with identical statistics: one type is cheaper.
        let mut l = Layout {
            types: (0..200).map(|i| u8::from(i >= 100)).collect(),
            num_types: 2,
            modes: vec![0, 0],
            map: vec![0, 1],
        };
        let cfg = Config {
            rounds: 3,
            refine_iters: 4,
            move_passes: 2,
            switch: 14.0,
            map_aware: true,
            passes: Passes::all(),
            batch: 64,
            global: 512,
        };
        let before = evaluate(&src, &l).unwrap();
        let after = optimize(&src, &mut l, &cfg).unwrap();
        assert!(after < before);
        assert_eq!(l.num_types, 1);
        assert_eq!(l.map, vec![0]);
    }
}

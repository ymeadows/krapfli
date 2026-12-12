//! Optimal length-limited prefix codes by the package-merge algorithm
//! (Larmore and Hirschberg, 1990).

use crate::checked;
use crate::ir::PrefixCode;

/// A node of the package-merge forest: a leaf or a package of two items.
#[derive(Debug, Clone, Copy)]
struct Node {
    weight: u64,
    /// Leaf symbol, or `None` for a package.
    leaf: Option<u16>,
    /// Children of a package (indexes into the arena).
    children: (u32, u32),
}

/// Builds an optimal prefix code for `histogram` with code lengths at most `max_len`.
///
/// - No used symbol: `Single(0)` (any one-symbol code is equally valid).
/// - One used symbol: `Single(symbol)`.
/// - Otherwise: `Lengths` satisfying Kraft equality with every used symbol
///   coded, minimizing `sum(histogram[i] * len[i])`.
///
/// Returns `None` if `2^max_len` is smaller than the number of used symbols,
/// if `max_len > 15`, or if the alphabet exceeds `u16` indexing.
#[must_use]
pub fn optimal_code(histogram: &[u32], max_len: u8) -> Option<PrefixCode> {
    if max_len > 15 || histogram.len() > usize::from(u16::MAX) {
        return None;
    }
    let mut leaves: Vec<(u64, u16)> = Vec::new();
    for (sym, &count) in histogram.iter().enumerate() {
        if count != 0 {
            leaves.push((u64::from(count), u16::try_from(sym).ok()?));
        }
    }
    match leaves.as_slice() {
        [] => return Some(PrefixCode::Single(0)),
        [(_, s)] => return Some(PrefixCode::Single(*s)),
        _ => {}
    }
    if leaves.len() > 1usize.checked_shl(u32::from(max_len))? {
        return None;
    }
    leaves.sort_unstable();
    let counts = package_merge(&leaves, max_len)?;
    let mut lengths = checked::filled(histogram.len(), 0u8)?;
    for (&(_, sym), &len) in leaves.iter().zip(counts.iter()) {
        *lengths.get_mut(usize::from(sym))? = len;
    }
    Some(PrefixCode::Lengths(lengths))
}

/// Runs package-merge over sorted leaves; returns the code length of each leaf.
fn package_merge(leaves: &[(u64, u16)], max_len: u8) -> Option<Vec<u8>> {
    let mut arena: Vec<Node> = leaves
        .iter()
        .map(|&(weight, sym)| Node {
            weight,
            leaf: Some(sym),
            children: (0, 0),
        })
        .collect();
    let leaf_ids: Vec<u32> = (0..u32::try_from(leaves.len()).ok()?).collect();
    let mut list = leaf_ids.clone();
    for _ in 1..max_len {
        let packages = make_packages(&mut arena, &list)?;
        list = merge(&arena, &leaf_ids, &packages)?;
    }
    let take = leaves.len().checked_mul(2)?.checked_sub(2)?;
    let mut depth = checked::filled(leaves.len(), 0u8)?;
    let mut stack: Vec<u32> = list.get(..take)?.to_vec();
    while let Some(id) = stack.pop() {
        let node = arena.get(usize::try_from(id).ok()?)?;
        if node.leaf.is_some() {
            let d = depth.get_mut(usize::try_from(id).ok()?)?;
            *d = d.checked_add(1)?;
        } else {
            stack.push(node.children.0);
            stack.push(node.children.1);
        }
    }
    Some(depth)
}

/// Pairs consecutive items of `list` into new package nodes.
fn make_packages(arena: &mut Vec<Node>, list: &[u32]) -> Option<Vec<u32>> {
    let mut out = checked::with_capacity(list.len() / 2);
    let (pairs, _) = list.as_chunks::<2>();
    for &[a, b] in pairs {
        let wa = arena.get(usize::try_from(a).ok()?)?.weight;
        let wb = arena.get(usize::try_from(b).ok()?)?.weight;
        let id = u32::try_from(arena.len()).ok()?;
        arena.push(Node {
            weight: wa.checked_add(wb)?,
            leaf: None,
            children: (a, b),
        });
        out.push(id);
    }
    Some(out)
}

/// Merges leaves and packages by weight, leaves first on ties.
fn merge(arena: &[Node], leaves: &[u32], packages: &[u32]) -> Option<Vec<u32>> {
    let weight = |id: u32| -> Option<u64> { Some(arena.get(usize::try_from(id).ok()?)?.weight) };
    let mut out = checked::with_capacity(leaves.len().saturating_add(packages.len()));
    let (mut i, mut j) = (0usize, 0usize);
    loop {
        match (leaves.get(i), packages.get(j)) {
            (Some(&a), Some(&b)) => {
                if weight(a)? <= weight(b)? {
                    out.push(a);
                    i = i.saturating_add(1);
                } else {
                    out.push(b);
                    j = j.saturating_add(1);
                }
            }
            (Some(&a), None) => {
                out.push(a);
                i = i.saturating_add(1);
            }
            (None, Some(&b)) => {
                out.push(b);
                j = j.saturating_add(1);
            }
            (None, None) => return Some(out),
        }
    }
}

/// Total bits to code `histogram` with `code`, or `None` if a used symbol is not coded.
#[must_use]
pub(crate) fn data_cost(histogram: &[u32], code: &PrefixCode) -> Option<u64> {
    let mut total = 0u64;
    for (sym, &count) in histogram.iter().enumerate() {
        if count == 0 {
            continue;
        }
        let len = super::symbol_cost(code, sym)?;
        total = total.saturating_add(u64::from(count).saturating_mul(u64::from(len)));
    }
    Some(total)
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
    use crate::prefix::kraft_sum;

    fn lengths(code: &PrefixCode) -> Vec<u8> {
        match code {
            PrefixCode::Lengths(l) => l.clone(),
            PrefixCode::Single(_) => Vec::new(),
        }
    }

    #[test]
    fn trivial_cases() {
        assert_eq!(optimal_code(&[0, 0], 15), Some(PrefixCode::Single(0)));
        assert_eq!(optimal_code(&[0, 5, 0], 15), Some(PrefixCode::Single(1)));
        assert_eq!(
            lengths(&optimal_code(&[3, 0, 9], 15).unwrap()),
            vec![1, 0, 1]
        );
        assert_eq!(optimal_code(&[1, 1, 1], 1), None);
        assert_eq!(optimal_code(&[1, 1], 16), None);
    }

    #[test]
    fn matches_huffman_when_unconstrained() {
        let hist = [45, 13, 12, 16, 9, 5];
        let l = lengths(&optimal_code(&hist, 15).unwrap());
        let cost: u64 = hist
            .iter()
            .zip(&l)
            .map(|(&h, &l)| u64::from(h) * u64::from(l))
            .sum();
        assert_eq!(cost, 224);
        assert_eq!(kraft_sum(&l), Some(1 << 15));
    }

    #[test]
    fn respects_limit() {
        let hist: Vec<u32> = (0..20).map(|i| 1u32 << i).collect();
        for max in 5..=15u8 {
            let l = lengths(&optimal_code(&hist, max).unwrap());
            assert!(l.iter().all(|&x| x >= 1 && x <= max));
            assert_eq!(kraft_sum(&l), Some(1 << 15));
        }
    }

    #[test]
    fn data_cost_counts() {
        let code = PrefixCode::Lengths(vec![1, 2, 2]);
        assert_eq!(data_cost(&[3, 1, 0], &code), Some(5));
        assert_eq!(data_cost(&[0, 0, 1, 1], &code), None);
        assert_eq!(data_cost(&[4], &PrefixCode::Single(0)), Some(0));
    }
}

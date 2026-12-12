//! Tree renumbering. The trees addressed by a context map may be written in
//! any order: renumbering changes the context map values (and their cost)
//! but neither the data bits nor the prefix code definitions.

/// Candidate orders (`order[new] = old`): first appearance in the map, and
/// decreasing number of contexts (ties by first appearance). Trees the map
/// never uses go last.
pub(super) fn candidate_orders(map: &[u8], num_trees: usize) -> Vec<Vec<usize>> {
    let mut first: Vec<usize> = Vec::with_capacity(num_trees);
    let mut seen = vec![false; num_trees];
    let mut count = vec![0usize; num_trees];
    for &v in map {
        let v = usize::from(v);
        if let Some(c) = count.get_mut(v) {
            *c = c.saturating_add(1);
        }
        if let Some(s) = seen.get_mut(v)
            && !*s
        {
            *s = true;
            first.push(v);
        }
    }
    for (t, &s) in seen.iter().enumerate() {
        if !s {
            first.push(t);
        }
    }
    let mut by_count = first.clone();
    by_count.sort_by_key(|&t| core::cmp::Reverse(count.get(t).copied().unwrap_or(0)));
    let mut out = vec![first];
    if out.first() != Some(&by_count) {
        out.push(by_count);
    }
    out.retain(|o| o.iter().enumerate().any(|(i, &t)| i != t));
    out
}

/// The map with every value `old` replaced by its position in `order`.
pub(super) fn relabel(map: &[u8], order: &[usize]) -> Option<Vec<u8>> {
    let mut new_of = vec![0u8; order.len()];
    for (new, &old) in order.iter().enumerate() {
        *new_of.get_mut(old)? = u8::try_from(new).ok()?;
    }
    map.iter()
        .map(|&v| new_of.get(usize::from(v)).copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders() {
        let map = [2u8, 2, 0, 2, 0, 3];
        let orders = candidate_orders(&map, 5);
        assert_eq!(orders, vec![vec![2, 0, 3, 1, 4]]);
        assert_eq!(relabel(&map, &orders[0]).unwrap(), vec![0, 0, 1, 0, 1, 2]);
        assert!(
            candidate_orders(&[0, 1, 1], 2)
                .iter()
                .all(|o| o == &vec![1, 0])
        );
        assert_eq!(candidate_orders(&[0, 0, 1], 2), Vec::<Vec<usize>>::new());
    }
}

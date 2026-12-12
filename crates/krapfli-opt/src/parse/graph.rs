//! The parse graph: up to `M` labels per output position, each the cheapest
//! known arrival with a distinct distance cache, plus the start queue.

use super::codes::cache_hash;
use crate::types::Error;

/// Marker for "no label".
pub(super) const NONE: u32 = u32::MAX;
/// Kind of an explicit (prefix-coded) backward distance.
pub(super) const KIND_EXPLICIT: u8 = 16;
/// Kind of an implicit last distance (command symbol below 128).
pub(super) const KIND_IMPLICIT: u8 = 17;
/// Kind of a static dictionary reference.
pub(super) const KIND_DICT: u8 = 18;

/// True when a command of this kind pushes its distance onto the cache.
pub(super) const fn pushes(kind: u8) -> bool {
    matches!(kind, 1..=KIND_EXPLICIT)
}

/// The cheapest known command ending at a position, for one cache state.
#[derive(Debug, Clone, Copy)]
pub(super) struct Label {
    /// Total cost of the parse up to this position.
    pub(super) cost: f64,
    /// Label where the command's insert starts.
    pub(super) pred: u32,
    /// Nearest label at or before this one whose command pushed a distance.
    pub(super) shortcut: u32,
    /// Distance as coded in the stream.
    pub(super) dist: u32,
    /// Output bytes produced by the copy.
    pub(super) len: u32,
    /// Hash of the distance cache after the command.
    pub(super) hash: u32,
    /// Short code 0..=15, or one of the `KIND_` constants.
    pub(super) kind: u8,
    /// Dictionary word length (dictionary references only).
    pub(super) word_len: u8,
}

const EMPTY: Label = Label {
    cost: f64::INFINITY,
    pred: NONE,
    shortcut: NONE,
    dist: 0,
    len: 0,
    hash: 0,
    kind: 0,
    word_len: 0,
};

/// A proposed arrival at a position.
#[derive(Debug, Clone, Copy)]
pub(super) struct Arrival {
    pub(super) cost: f64,
    pub(super) pred: u32,
    pub(super) pred_shortcut: u32,
    pub(super) dist: u32,
    pub(super) len: u32,
    pub(super) kind: u8,
    pub(super) word_len: u8,
    /// Distance cache after the command.
    pub(super) cache: [u32; 4],
}

/// Labels of every position.
pub(super) struct Graph {
    labels: Vec<Label>,
    m: usize,
    start_cache: [u32; 4],
}

impl Graph {
    /// A graph over positions `0..=n` with `m` labels per position.
    pub(super) fn new(n: usize, m: usize, start_cache: [u32; 4]) -> Result<Self, Error> {
        let m = m.max(1);
        let count = n
            .checked_add(1)
            .and_then(|x| x.checked_mul(m))
            .ok_or(Error::AllocationFailed)?;
        if u32::try_from(count).is_err() {
            return Err(Error::AllocationFailed);
        }
        let mut labels = Vec::new();
        labels
            .try_reserve_exact(count)
            .map_err(|_| Error::AllocationFailed)?;
        labels.resize(count, EMPTY);
        if let Some(root) = labels.first_mut() {
            *root = Label {
                cost: 0.0,
                hash: cache_hash(start_cache),
                ..EMPTY
            };
        }
        Ok(Self {
            labels,
            m,
            start_cache,
        })
    }

    /// Index of label `slot` of position `node`.
    pub(super) fn index(&self, node: usize, slot: usize) -> usize {
        node.saturating_mul(self.m).saturating_add(slot)
    }

    /// Position of a label index.
    pub(super) fn node_of(&self, label: u32) -> usize {
        usize::try_from(label)
            .unwrap_or(usize::MAX)
            .checked_div(self.m)
            .unwrap_or(0)
    }

    /// The label at `index`.
    pub(super) fn get(&self, index: u32) -> Option<&Label> {
        self.labels.get(usize::try_from(index).ok()?)
    }

    /// The labels of position `node`.
    pub(super) fn at(&self, node: usize) -> &[Label] {
        let lo = self.index(node, 0);
        self.labels
            .get(lo..lo.saturating_add(self.m))
            .unwrap_or(&[])
    }

    /// The distance cache after the command of `label`.
    pub(super) fn cache_of(&self, label: u32) -> [u32; 4] {
        let mut pushed = [0u32; 4];
        let mut count = 0usize;
        let mut x = self.get(label).map_or(NONE, |l| l.shortcut);
        while let Some(lab) = self.get(x) {
            let Some(slot) = pushed.get_mut(count) else {
                break;
            };
            *slot = lab.dist;
            count = count.saturating_add(1);
            x = self.get(lab.pred).map_or(NONE, |p| p.shortcut);
        }
        let from_start = self.start_cache.iter();
        let mut out = pushed;
        for (o, v) in out.iter_mut().skip(count).zip(from_start) {
            *o = *v;
        }
        out
    }

    /// The cost an arrival at `node` must beat to be recorded.
    pub(super) fn threshold(&self, node: usize) -> f64 {
        if self.m == 1 {
            return self.labels.get(node).map_or(f64::NEG_INFINITY, |l| l.cost);
        }
        self.at(node)
            .iter()
            .map(|l| l.cost)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Records `a` at position `node` if it is among the `m` best distinct caches.
    pub(super) fn relax(&mut self, node: usize, a: &Arrival) {
        let lo = self.index(node, 0);
        let m = self.m;
        let Some(slots) = self.labels.get_mut(lo..lo.saturating_add(m)) else {
            return;
        };
        let (slot, hash) = if m == 1 {
            match slots.first() {
                Some(l) if a.cost < l.cost => (0, 0),
                _ => return,
            }
        } else {
            match choose_slot(slots, a) {
                Some(x) => x,
                None => return,
            }
        };
        let index = u32::try_from(lo.saturating_add(slot)).unwrap_or(NONE);
        if let Some(l) = slots.get_mut(slot) {
            *l = Label {
                cost: a.cost,
                pred: a.pred,
                shortcut: if pushes(a.kind) {
                    index
                } else {
                    a.pred_shortcut
                },
                dist: a.dist,
                len: a.len,
                hash,
                kind: a.kind,
                word_len: a.word_len,
            };
        }
    }
}

/// The slot an arrival replaces among labels with distinct caches, with its hash.
fn choose_slot(slots: &[Label], a: &Arrival) -> Option<(usize, u32)> {
    let mut worst = 0usize;
    let mut worst_cost = f64::NEG_INFINITY;
    for (i, l) in slots.iter().enumerate() {
        if l.cost > worst_cost {
            worst_cost = l.cost;
            worst = i;
        }
    }
    if a.cost >= worst_cost {
        return None;
    }
    let hash = cache_hash(a.cache);
    for (i, l) in slots.iter().enumerate() {
        if l.cost.is_finite() && l.hash == hash {
            return (a.cost < l.cost).then_some((i, hash));
        }
    }
    Some((worst, hash))
}

/// A candidate command start: a label and what the parser needs from it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Start {
    pub(super) cost: f64,
    /// Cost minus the literal cost of the prefix (the queue order).
    pub(super) costdiff: f64,
    pub(super) label: u32,
    pub(super) shortcut: u32,
    pub(super) node: usize,
    pub(super) cache: [u32; 4],
    pub(super) cmd_type: u8,
}

/// The `k` best starts seen so far, ordered by `costdiff`.
pub(super) struct StartQueue {
    entries: Vec<Start>,
    k: usize,
}

impl StartQueue {
    pub(super) fn new(k: usize) -> Self {
        Self {
            entries: Vec::with_capacity(k.saturating_add(1)),
            k: k.max(1),
        }
    }

    pub(super) fn entries(&self) -> &[Start] {
        &self.entries
    }

    pub(super) fn push(&mut self, s: Start) {
        let at = self.entries.partition_point(|e| e.costdiff <= s.costdiff);
        if at >= self.k {
            return;
        }
        self.entries.insert(at, s);
        self.entries.truncate(self.k);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn arrival(cost: f64, pred: u32, kind: u8, dist: u32, cache: [u32; 4]) -> Arrival {
        Arrival {
            cost,
            pred,
            pred_shortcut: NONE,
            dist,
            len: 2,
            kind,
            word_len: 0,
            cache,
        }
    }

    #[test]
    fn cache_walk_and_labels() {
        let start = [4, 11, 15, 16];
        let mut g = Graph::new(10, 2, start).unwrap();
        g.relax(2, &arrival(5.0, 0, KIND_EXPLICIT, 7, [7, 4, 11, 15]));
        let l2 = u32::try_from(g.index(2, 0)).unwrap();
        assert_eq!(g.cache_of(l2), [7, 4, 11, 15]);
        let mut a = arrival(9.0, l2, 0, 7, [7, 4, 11, 15]);
        a.pred_shortcut = g.get(l2).unwrap().shortcut;
        g.relax(4, &a);
        let l4 = u32::try_from(g.index(4, 0)).unwrap();
        assert_eq!(g.cache_of(l4), [7, 4, 11, 15]);
        // A second label with another cache is kept; a costlier duplicate is not.
        g.relax(4, &arrival(10.0, 0, KIND_EXPLICIT, 3, [3, 4, 11, 15]));
        g.relax(4, &arrival(11.0, 0, KIND_EXPLICIT, 3, [3, 4, 11, 15]));
        let costs: Vec<f64> = g.at(4).iter().map(|l| l.cost).collect();
        assert_eq!(costs, vec![9.0, 10.0]);
        assert_eq!(g.cache_of(0), start);
        assert_eq!(g.node_of(l4), 4);
    }

    #[test]
    fn queue_keeps_best() {
        let mut q = StartQueue::new(2);
        for (i, c) in [3.0, 1.0, 2.0, 0.5].iter().enumerate() {
            q.push(Start {
                cost: *c,
                costdiff: *c,
                label: u32::try_from(i).unwrap(),
                shortcut: NONE,
                node: i,
                cache: [0; 4],
                cmd_type: 0,
            });
        }
        let got: Vec<f64> = q.entries().iter().map(|s| s.costdiff).collect();
        assert_eq!(got, vec![0.5, 1.0]);
    }
}

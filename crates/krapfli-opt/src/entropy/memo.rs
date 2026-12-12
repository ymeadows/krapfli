//! Memos of pure computations, keyed by their full inputs, so a hit
//! returns exactly what the computation would.
//!
//! - Exact tree costs (per thread): the near-exact layout cost rebuilds the
//!   optimal code of every tree, yet most trees are unchanged between
//!   consecutive evaluations.
//! - Re-clustered layouts (shared by the jobs of one category search):
//!   candidates with different switch costs often reach the same layout.

use super::engine::Layout;
use crate::types::Error;
use core::hash::{BuildHasherDefault, Hasher};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Condvar, Mutex};

/// Entries kept per thread before the memo is cleared.
const CAPACITY: usize = 1 << 12;

/// A fast non-cryptographic hasher (multiply and rotate per 8-byte word).
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct WordHasher(u64);

impl WordHasher {
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517C_C1B7_2722_0A95);
    }
}

impl Hasher for WordHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for w in words {
            self.mix(u64::from_le_bytes(*w));
        }
        for &b in rest {
            self.mix(u64::from(b));
        }
    }

    fn write_u32(&mut self, i: u32) {
        self.mix(u64::from(i));
    }

    fn write_u64(&mut self, i: u64) {
        self.mix(i);
    }

    fn write_usize(&mut self, i: usize) {
        self.mix(u64::try_from(i).unwrap_or(u64::MAX));
    }
}

type Map = HashMap<Box<[u32]>, u64, BuildHasherDefault<WordHasher>>;

thread_local! {
    static TREES: RefCell<Map> = RefCell::new(Map::default());
}

/// `compute(hist)`, memoized per thread by the content of `hist`.
///
/// # Errors
/// Whatever `compute` returns (errors are not memoized).
pub(super) fn tree_cost<E>(
    hist: &[u32],
    compute: impl FnOnce(&[u32]) -> Result<u64, E>,
) -> Result<u64, E> {
    if let Some(v) = TREES.with(|m| m.borrow().get(hist).copied()) {
        return Ok(v);
    }
    let v = compute(hist)?;
    TREES.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() >= CAPACITY {
            m.clear();
        }
        m.insert(hist.into(), v);
    });
    Ok(v)
}

/// Most bytes of layouts a [`LayoutMemo`] keeps.
const LAYOUT_BYTES: usize = 64 << 20;

/// Inputs of one re-clustering besides the (fixed) source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ReclusterKey {
    /// The layout re-clustered.
    pub(super) layout: Layout,
    /// From scratch or incremental.
    pub(super) scratch: bool,
    /// The configuration fields re-clustering reads.
    pub(super) params: [usize; 5],
}

fn layout_bytes(l: &Layout) -> usize {
    l.types
        .len()
        .saturating_add(l.map.len())
        .saturating_add(l.modes.len())
}

/// A memo entry: being computed by some thread, or done.
#[derive(Debug)]
enum Slot {
    Pending,
    Done(Layout),
}

type Table = HashMap<ReclusterKey, Slot, BuildHasherDefault<WordHasher>>;

/// Re-clustering results of one source, shared between threads. A thread
/// asking for a result another thread is computing waits for it.
#[derive(Debug, Default)]
pub(super) struct LayoutMemo {
    inner: Mutex<(Table, usize)>,
    ready: Condvar,
}

/// Removes a pending entry (and wakes waiters) unless completed.
struct PendingGuard<'m> {
    memo: &'m LayoutMemo,
    key: Option<ReclusterKey>,
}

impl Drop for PendingGuard<'_> {
    fn drop(&mut self) {
        if let Some(key) = self.key.take()
            && let Ok(mut guard) = self.memo.inner.lock()
        {
            guard.0.remove(&key);
            self.memo.ready.notify_all();
        }
    }
}

impl LayoutMemo {
    /// `compute()`, memoized by `key`.
    ///
    /// # Errors
    /// Whatever `compute` returns (errors are not memoized).
    pub(super) fn recluster(
        &self,
        key: ReclusterKey,
        compute: impl FnOnce() -> Result<Layout, Error>,
    ) -> Result<Layout, Error> {
        let Ok(mut guard) = self.inner.lock() else {
            return compute();
        };
        loop {
            match guard.0.get(&key) {
                Some(Slot::Done(hit)) => return Ok(hit.clone()),
                Some(Slot::Pending) => match self.ready.wait(guard) {
                    Ok(g) => guard = g,
                    Err(_) => return compute(),
                },
                None => break,
            }
        }
        guard.0.insert(key.clone(), Slot::Pending);
        drop(guard);
        let mut pending = PendingGuard {
            memo: self,
            key: Some(key),
        };
        let out = compute()?;
        if let (Ok(mut guard), Some(key)) = (self.inner.lock(), pending.key.take()) {
            let size = layout_bytes(&key.layout).saturating_add(layout_bytes(&out));
            if guard.1.saturating_add(size) <= LAYOUT_BYTES {
                guard.1 = guard.1.saturating_add(size);
                guard.0.insert(key, Slot::Done(out.clone()));
            } else {
                guard.0.remove(&key);
            }
            self.ready.notify_all();
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memoizes() {
        let calls = core::cell::Cell::new(0u32);
        let f = |h: &[u32]| -> Result<u64, ()> {
            calls.set(calls.get().saturating_add(1));
            Ok(h.iter().map(|&x| u64::from(x)).sum())
        };
        assert_eq!(tree_cost(&[1, 2, 3], f), Ok(6));
        assert_eq!(tree_cost(&[1, 2, 3], f), Ok(6));
        assert_eq!(tree_cost(&[1, 2, 4], f), Ok(7));
        assert_eq!(calls.get(), 2);
    }
}

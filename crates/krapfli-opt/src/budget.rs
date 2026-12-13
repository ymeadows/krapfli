//! Time and memory limits checked while the optimizers run.

use crate::parse::DEFAULT_LABEL_MEMORY;
use crate::types::Options;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Largest meta-block (in bytes) whose match table is built once and kept for
/// all its parses (about 50 bytes per byte) when no memory budget is given.
/// Larger meta-blocks run the match finder again for every parse through a
/// sliding window, which keeps memory bounded by the parse segment size.
const TABLE_LIMIT: usize = 1 << 20;

/// Match table bytes per meta-block byte, a conservative estimate.
const TABLE_BYTES_PER_BYTE: usize = 64;

/// The limits of one run and whether they stopped it, and the dictionary
/// index the caller chose.
#[derive(Debug)]
pub(crate) struct Budget {
    deadline: Option<Instant>,
    cancel: Option<std::sync::Arc<AtomicBool>>,
    memory: Option<usize>,
    stopped: AtomicBool,
    pub(crate) dict: Option<std::sync::Arc<crate::dict::DictIndex>>,
    /// Match tables shared with other runs on the same data.
    pub(crate) tables: Option<std::sync::Arc<crate::parse::MatchTableCache>>,
}

impl Budget {
    /// The limits of `options`.
    pub(crate) fn new(options: &Options) -> Self {
        Self {
            deadline: options.deadline,
            cancel: options.cancel.clone(),
            memory: options.memory_bytes,
            stopped: AtomicBool::new(false),
            dict: options.dict.clone(),
            tables: options.match_tables.clone(),
        }
    }

    /// No limits.
    pub(crate) fn unlimited() -> Self {
        Self::new(&Options::default())
    }

    /// Whether new work must not start; remembers a stop.
    pub(crate) fn expired(&self) -> bool {
        if self.stopped.load(Ordering::Relaxed) {
            return true;
        }
        let late = self.deadline.is_some_and(|d| Instant::now() >= d);
        let cancelled = self
            .cancel
            .as_ref()
            .is_some_and(|c| c.load(Ordering::Relaxed));
        if late || cancelled {
            self.stopped.store(true, Ordering::Relaxed);
        }
        late || cancelled
    }

    /// Whether a limit stopped any work.
    pub(crate) fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    /// Memory budget of the parse graph: half the budget, at most the default.
    pub(crate) fn label_memory(&self) -> usize {
        self.memory
            .map_or(DEFAULT_LABEL_MEMORY, |m| (m / 2).min(DEFAULT_LABEL_MEMORY))
    }

    /// Whether no memory budget is given.
    pub(crate) fn memory_free(&self) -> bool {
        self.memory.is_none()
    }

    /// Whether a meta-block of `len` bytes keeps the dictionary references
    /// of all its positions: within the match table's size limit and without
    /// a memory budget (the references are not counted against one).
    pub(crate) fn keeps_dict_table(&self, len: usize) -> bool {
        len <= TABLE_LIMIT && self.memory.is_none()
    }

    /// Whether a meta-block of `len` bytes keeps a match table: within the
    /// default size limit and, with a budget, within half of it.
    pub(crate) fn keeps_table(&self, len: usize) -> bool {
        len <= TABLE_LIMIT
            && self
                .memory
                .is_none_or(|m| len.saturating_mul(TABLE_BYTES_PER_BYTE) <= m / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn deadline_and_cancel_stop_and_are_remembered() {
        let free = Budget::unlimited();
        assert!(!free.expired() && !free.stopped());
        let past = Instant::now().checked_sub(Duration::from_millis(1));
        let late = Budget::new(&Options {
            deadline: past,
            ..Options::default()
        });
        assert!(past.is_none() || (late.expired() && late.stopped()));
        let flag = Arc::new(AtomicBool::new(false));
        let cancel = Budget::new(&Options {
            cancel: Some(Arc::clone(&flag)),
            ..Options::default()
        });
        assert!(!cancel.expired());
        flag.store(true, Ordering::Relaxed);
        assert!(cancel.expired());
        flag.store(false, Ordering::Relaxed);
        assert!(cancel.expired(), "a stop is remembered");
    }

    #[test]
    fn memory_budget_bounds_tables_and_labels() {
        let free = Budget::unlimited();
        assert_eq!(free.label_memory(), DEFAULT_LABEL_MEMORY);
        assert!(free.keeps_table(TABLE_LIMIT) && !free.keeps_table(TABLE_LIMIT + 1));
        let small = Budget::new(&Options {
            memory_bytes: Some(1 << 20),
            ..Options::default()
        });
        assert_eq!(small.label_memory(), 1 << 19);
        assert!(small.keeps_table(4096) && !small.keeps_table(1 << 16));
    }
}

// SPDX-License-Identifier: MIT
//! Tests of the time limits and the memory accounting of [`Budget`].

use super::*;
use std::sync::Arc;
use std::time::Duration;

const MIB: usize = 1 << 20;

fn with_memory(bytes: usize) -> Budget {
    Budget::new(&Options {
        memory_bytes: Some(bytes),
        ..Options::default()
    })
}

fn size(len: usize) -> BlockSize {
    BlockSize {
        len,
        indexed: len,
        data_len: len,
        span: len.min(73_728),
        label_bytes: 32,
        labels: 4,
    }
}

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
fn without_a_budget_the_defaults_apply() {
    let free = Budget::unlimited();
    let small = free.plan_block(&size(TABLE_LIMIT), 10);
    assert_eq!(
        small,
        Some(BlockPlan {
            table: Some(usize::MAX),
            label_memory: DEFAULT_LABEL_MEMORY,
        })
    );
    let large = free.plan_block(&size(TABLE_LIMIT + 1), 1000);
    assert_eq!(large.map(|p| p.table), Some(None));
    assert!(free.fits_whole(usize::MAX, 1000));
    assert_eq!(free.entropy_threads(8, &size(usize::MAX), 1000), 8);
    assert!(free.keeps_dict_table(TABLE_LIMIT) && !free.keeps_dict_table(TABLE_LIMIT + 1));
}

#[test]
fn a_budget_charges_the_run_the_work_and_the_source() {
    let budget = with_memory(256 * MIB);
    // Small: a table within half of what remains, labels from the rest.
    let plan = budget.plan_block(&size(64 << 10), 10).unwrap();
    let rest = 256 * MIB - (64 << 10) * (RUN_BYTES_PER_BYTE + work_per_byte(10));
    let table = (64 << 10) * TABLE_BYTES_PER_BYTE;
    assert_eq!(
        plan.table,
        Some((64 << 10) * TABLE_MATCH_BYTES_PER_BYTE / 8)
    );
    assert_eq!(
        plan.label_memory,
        rest - table - (64 << 10) * GRAPH_BYTES_PER_POSITION
    );
    // A meta-block whose table does not fit half of what remains runs the
    // finder; one whose work does not fit at all is kept.
    let mid = with_memory(128 * MIB).plan_block(&size(MIB), 10).unwrap();
    assert_eq!(mid.table, None);
    assert!(mid.label_memory < plan.label_memory);
    assert!(budget.plan_block(&size(MIB), 10).unwrap().table.is_some());
    assert_eq!(budget.plan_block(&size(4 * MIB), 10), None);
    assert!(budget.plan_block(&size(4 * MIB), 1).is_some());
}

#[test]
fn the_smallest_parse_must_fit_or_the_block_is_kept() {
    // Larger than a kept table may be: the finder is charged.
    let len = TABLE_LIMIT + 1;
    let s = size(len);
    let need = len * (RUN_BYTES_PER_BYTE + work_per_byte(1))
        + window_bytes(&s).unwrap()
        + s.span * GRAPH_BYTES_PER_POSITION
        + (s.span + 1) * s.label_bytes;
    assert!(with_memory(need).plan_block(&s, 1).is_some());
    assert_eq!(with_memory(need - 1).plan_block(&s, 1), None);
    // Arithmetic that would overflow refuses instead of wrapping.
    let huge = BlockSize {
        len: usize::MAX / 2,
        ..s
    };
    assert_eq!(with_memory(usize::MAX).plan_block(&huge, 1), None);
    assert_eq!(
        with_memory(usize::MAX)
            .plan_block(&s, 1)
            .map(|p| p.label_memory),
        Some(DEFAULT_LABEL_MEMORY)
    );
}

#[test]
fn structure_and_threads_follow_the_whole_input() {
    let budget = with_memory(256 * MIB);
    assert!(budget.fits_whole(MIB, 10));
    assert!(!budget.fits_whole(4 * MIB, 10));
    assert!(!budget.fits_whole(usize::MAX, 1));
    // 1 MiB at level 10 keeps its 64 MiB table; the rest beside the work
    // and the graph at 4 labels is shared by threads of 16 MiB each.
    let mib = size(MIB);
    let spare = 256 * MIB
        - MIB * (RUN_BYTES_PER_BYTE + work_per_byte(10) + TABLE_BYTES_PER_BYTE)
        - mib.span * GRAPH_BYTES_PER_POSITION
        - 4 * (mib.span + 1) * mib.label_bytes;
    let fit = spare / (16 * MIB) + 1;
    assert_eq!(budget.entropy_threads(64, &mib, 10), fit);
    assert_eq!(budget.entropy_threads(2, &mib, 10), 2);
    assert_eq!(budget.entropy_threads(8, &size(4 * MIB), 10), 1);
    assert_eq!(budget.entropy_threads(0, &mib, 10), 1);
}

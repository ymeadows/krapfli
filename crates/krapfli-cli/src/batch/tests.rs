// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn parallelism_shares_the_cores() {
    // One file: one job with all cores (at most 8 threads), as before batches existed.
    assert_eq!(parallelism(None, None, 1, 12), (1, 8));
    assert_eq!(parallelism(None, None, 1, 4), (1, 4));
    // Many files: one job per core, one thread each.
    assert_eq!(parallelism(None, None, 100, 8), (8, 1));
    // Fewer files than cores: the spare cores become threads.
    assert_eq!(parallelism(None, None, 2, 8), (2, 4));
    // Explicit values are honored; the other is derived.
    assert_eq!(parallelism(Some(2), None, 100, 8), (2, 4));
    assert_eq!(parallelism(None, Some(4), 100, 8), (2, 4));
    assert_eq!(parallelism(Some(3), Some(3), 100, 8), (3, 3));
    // Never more jobs than files, never zero.
    assert_eq!(parallelism(Some(16), None, 3, 8), (3, 2));
    assert_eq!(parallelism(None, None, 0, 0), (1, 1));
    assert_eq!(parallelism(None, Some(64), 10, 8), (1, 64));
}

#[test]
fn totals_count_each_outcome() {
    let mut t = Totals::default();
    let mut r = failed_report(CliError::Run(RunError::OutOfMemory));
    t.add(&r);
    r.outcome = Outcome::Written;
    r.input_bytes = Some(10);
    r.output_bytes = Some(4);
    t.add(&r);
    r.outcome = Outcome::Planned;
    t.add(&r);
    r.outcome = Outcome::Skipped(job::SkipReason::NotSmaller);
    t.add(&r);
    assert_eq!(
        t,
        Totals {
            files: 4,
            written: 1,
            skipped: 1,
            failed: 1,
            planned: 1,
            input_bytes: 10,
            output_bytes: 4
        }
    );
}

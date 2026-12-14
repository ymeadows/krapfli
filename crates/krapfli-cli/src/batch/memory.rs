// SPDX-License-Identifier: MIT
//! How `--memory-limit` is divided within one job.
//!
//! The limit (each job's share of it with `--jobs`) is spent in this order,
//! with checked arithmetic, before the buffers are allocated:
//!
//! 1. What the job holds throughout: [`FIXED_BYTES`] (the static dictionary
//!    index, thread stacks, code tables), [`HELD_BYTES_PER_BYTE`] per byte
//!    of the data (the data, the seed streams and their parsed form, the
//!    candidates, and the decoder's output buffer while verifying), and the
//!    stream being recompressed, if any.
//! 2. One slot per worker thread, the larger of:
//!    - the reference encoder's working set, [`ENCODER_BYTES_PER_BYTE`] per
//!      byte (measured at about 14 for quality 11, any window), and
//!    - one optimizer run's budget: what
//!      [`krapfli_opt::memory_need`] says the run needs to work as without a
//!      budget, capped by what remains after step 1. The optimizer charges
//!      its own structures against it and degrades (fewer labels per
//!      position, no kept match table, skipped stages or meta-blocks) when
//!      they do not fit.
//!
//! The thread count is lowered until the slots fit; a job whose held bytes
//! plus one encoder slot do not fit is refused with
//! [`RunError::MemoryLimit`], since even the stock seed cannot be produced.
//! The optimizer budget never depends on the thread count, so neither does
//! the output.
//!
//! The coefficients are upper estimates measured with a counting allocator
//! and the system's peak memory footprint. Not counted: allocator overhead
//! and freed memory the system allocator keeps (see docs/CLI.md for the
//! measured slack).

use crate::error::RunError;

/// Bytes a job holds whatever its input.
pub const FIXED_BYTES: u64 = 32 << 20;

/// Bytes a job holds per byte of its data.
pub const HELD_BYTES_PER_BYTE: u64 = 12;

/// Working set of one reference encoder run per byte of its input. Measured on
/// December 13, 2026 for `krapfli-seed` at quality 11: at most 19 bytes per
/// byte (4 MiB of English text), 14 on random bytes, 18 on a 16 MiB binary.
/// Remeasured the same day after the encoder stopped keeping per-meta-block
/// scratch: at most 18 (17.7, the same text at window 24), 14 on random bytes,
/// 17 on the binary; 20 keeps a 10% margin above the worst case.
pub const ENCODER_BYTES_PER_BYTE: u64 = 20;

/// Worker threads and the optimizer budget of one job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// Worker threads.
    pub threads: usize,
    /// Memory budget of each optimizer run (`None`: no limit).
    pub optimizer: Option<usize>,
}

/// The plan of a job with `limit` bytes (`None`: no limit) that wants
/// `wanted` threads for `data_len` bytes of data (plus `original_len` bytes
/// of a stream being recompressed) at effort `effort`.
///
/// # Errors
/// [`RunError::MemoryLimit`] when the held bytes plus one encoder slot
/// exceed the limit.
pub fn plan(
    limit: Option<u64>,
    wanted: usize,
    (data_len, original_len): (usize, usize),
    effort: u32,
) -> Result<Plan, RunError> {
    let Some(limit) = limit else {
        return Ok(Plan {
            threads: wanted,
            optimizer: None,
        });
    };
    let len = u64::try_from(data_len).unwrap_or(u64::MAX);
    let held = len
        .saturating_mul(HELD_BYTES_PER_BYTE)
        .saturating_add(FIXED_BYTES)
        .saturating_add(u64::try_from(original_len).unwrap_or(u64::MAX));
    let encoder = len.saturating_mul(ENCODER_BYTES_PER_BYTE);
    let needed = held.saturating_add(encoder);
    let room = limit
        .checked_sub(held)
        .filter(|&r| r >= encoder)
        .ok_or(RunError::MemoryLimit { needed, limit })?;
    let need = u64::try_from(krapfli_opt::memory_need(data_len, effort)).unwrap_or(u64::MAX);
    let optimizer = need.min(room);
    let slot = optimizer.max(encoder).max(1);
    let fit = usize::try_from(room.checked_div(slot).unwrap_or(1)).unwrap_or(usize::MAX);
    Ok(Plan {
        threads: wanted.min(fit).max(1),
        optimizer: Some(usize::try_from(optimizer).unwrap_or(usize::MAX)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    #[test]
    fn no_limit_changes_nothing() {
        let p = plan(None, 6, (1 << 30, 0), 1000).unwrap();
        assert_eq!(
            p,
            Plan {
                threads: 6,
                optimizer: None
            }
        );
    }

    #[test]
    fn the_optimizer_budget_does_not_depend_on_threads() {
        let len = 4 << 20;
        let one = plan(Some(256 * MIB), 1, (len, 0), 10).unwrap();
        let eight = plan(Some(256 * MIB), 8, (len, 0), 10).unwrap();
        assert_eq!(one.optimizer, eight.optimizer);
        let held = FIXED_BYTES + 12 * 4 * MIB;
        assert_eq!(
            one.optimizer,
            Some(usize::try_from(256 * MIB - held).unwrap())
        );
        assert_eq!(eight.threads, 1);
        // A small input gets what it needs, and threads share the rest.
        let small = plan(Some(256 * MIB), 8, (64 << 10, 0), 10).unwrap();
        let need = krapfli_opt::memory_need(64 << 10, 10);
        assert_eq!(small.optimizer, Some(need));
        assert!(small.threads > 1);
        let room = 256 * MIB - FIXED_BYTES - 12 * (64 << 10);
        assert!(u64::try_from(need).unwrap() * u64::try_from(small.threads).unwrap() <= room);
    }

    #[test]
    fn a_limit_below_the_stock_seed_is_refused() {
        let len = 1 << 20;
        let needed = FIXED_BYTES + (HELD_BYTES_PER_BYTE + ENCODER_BYTES_PER_BYTE) * MIB + 5;
        assert!(plan(Some(needed), 2, (len, 5), 5).is_ok());
        match plan(Some(needed - 1), 2, (len, 5), 5) {
            Err(RunError::MemoryLimit { needed: n, limit }) => {
                assert_eq!((n, limit), (needed, needed - 1));
            }
            other => panic!("{other:?}"),
        }
        assert!(plan(Some(u64::MAX), 2, (usize::MAX, usize::MAX), 5).is_err());
    }
}

// SPDX-License-Identifier: MIT
//! Split candidates taken from the entropy structure of a meta-block.
//!
//! Evenly spaced cuts miss the places where the statistics change. The
//! boundaries of the literal, command, and distance block splits mark such
//! places (the entropy stage put them where a new histogram pays), so they
//! are offered as meta-block cuts too, as the command index at or after each
//! boundary.

use crate::checked;
use krapfli::ir::{BlockSplit, Command, CompressedMetaBlock, DistSymbol};

/// Symbol counts at which the blocks of `split` end (all but the last).
fn ends(split: &BlockSplit) -> Vec<u64> {
    let mut out = Vec::new();
    let mut at = 0u64;
    let blocks = split.lengths.len().saturating_sub(1);
    for &len in split.lengths.iter().take(blocks) {
        at = at.saturating_add(u64::from(len));
        out.push(at);
    }
    out
}

/// Whether `cmd` codes a distance symbol.
fn reads_distance(cmd: &Command) -> bool {
    cmd.copy_len > 0 && cmd.dist_symbol != DistSymbol::Implicit
}

/// For each command index, the literals and distance symbols before it.
fn prefix_counts(mb: &CompressedMetaBlock) -> Vec<(u64, u64)> {
    let mut out = checked::with_capacity(mb.commands.len());
    let (mut lits, mut dists) = (0u64, 0u64);
    for cmd in &mb.commands {
        out.push((lits, dists));
        lits = lits.saturating_add(u64::from(cmd.insert_len));
        dists = dists.saturating_add(u64::from(reads_distance(cmd)));
    }
    out
}

/// Command indices (in `1..commands.len()`, sorted, deduplicated) at the
/// block boundaries of `mb`'s three block splits, thinned evenly to at most
/// `count` of them.
pub(super) fn boundary_cuts(mb: &CompressedMetaBlock, count: usize) -> Vec<usize> {
    let n = mb.commands.len();
    let before = prefix_counts(mb);
    let mut all: Vec<usize> = Vec::new();
    for end in ends(&mb.literal_split) {
        all.push(before.partition_point(|&(l, _)| l < end));
    }
    for end in ends(&mb.distance_split) {
        all.push(before.partition_point(|&(_, d)| d < end));
    }
    for end in ends(&mb.command_split) {
        all.push(usize::try_from(end).unwrap_or(usize::MAX));
    }
    all.retain(|&at| at > 0 && at < n);
    all.sort_unstable();
    all.dedup();
    thin(&all, count)
}

/// At most `count` evenly spread elements of `all` (all of them if fewer).
fn thin(all: &[usize], count: usize) -> Vec<usize> {
    if all.len() <= count {
        return all.to_vec();
    }
    let mut out: Vec<usize> = (0..count)
        .filter_map(|k| {
            let i = k
                .saturating_mul(2)
                .saturating_add(1)
                .saturating_mul(all.len())
                .checked_div(count.saturating_mul(2))?;
            all.get(i).copied()
        })
        .collect();
    out.dedup();
    out
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests build small fixtures with `vec!` and sort and slice them directly"
)]
mod tests {
    use super::*;
    use krapfli::ir::{ContextMode, DistanceParams};

    fn block() -> CompressedMetaBlock {
        let cmd = Command {
            insert_len: 2,
            copy_len: 3,
            distance: 1,
            dist_symbol: DistSymbol::Explicit,
        };
        let split = |types: Vec<u8>, lengths: Vec<u32>| BlockSplit {
            num_types: 2,
            types,
            lengths,
        };
        CompressedMetaBlock {
            commands: vec![cmd; 10],
            literals: vec![b'a'; 20],
            distance_params: DistanceParams::default(),
            literal_split: split(vec![0, 1], vec![7, 13]),
            command_split: split(vec![0, 1, 0], vec![2, 6, 2]),
            distance_split: split(vec![0, 1], vec![5, 5]),
            context_modes: vec![ContextMode::Lsb6; 2],
            literal_context_map: vec![0; 128],
            distance_context_map: vec![0; 8],
            codes: None,
        }
    }

    #[test]
    fn cuts_follow_block_boundaries() {
        // Literal block ends after literal 7: command 4 is the first with 8
        // literals before it. Command blocks end at 2 and 8, distance at 5.
        assert_eq!(boundary_cuts(&block(), 10), vec![2, 4, 5, 8]);
        assert_eq!(boundary_cuts(&block(), 2).len(), 2);
        assert_eq!(boundary_cuts(&block(), 0), Vec::<usize>::new());
    }

    #[test]
    fn thinning_spreads_evenly() {
        let all: Vec<usize> = (1..=100).collect();
        assert_eq!(thin(&all, 4), vec![13, 38, 63, 88]);
        assert_eq!(thin(&all[..3], 4), vec![1, 2, 3]);
    }
}

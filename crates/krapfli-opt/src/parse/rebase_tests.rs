// SPDX-License-Identifier: MIT
//! Tests of the distance code repair helpers.

use super::*;

fn cmd(copy_len: u32, dist_symbol: DistSymbol) -> Command {
    Command {
        insert_len: 1,
        copy_len,
        distance: 4,
        dist_symbol,
    }
}

#[test]
fn only_copies_with_a_distance_symbol_read_one() {
    assert!(!reads_distance(&cmd(0, DistSymbol::Implicit)));
    assert!(!reads_distance(&cmd(0, DistSymbol::Explicit)));
    assert!(!reads_distance(&cmd(4, DistSymbol::Implicit)));
    assert!(reads_distance(&cmd(4, DistSymbol::Cache(0))));
    assert!(reads_distance(&cmd(4, DistSymbol::Explicit)));
}

fn inserted(lengths: &[u32], at: u64) -> Vec<u32> {
    let mut split = BlockSplit {
        num_types: 2,
        types: lengths.iter().map(|_| 0).collect(),
        lengths: lengths.to_vec(),
    };
    insert_symbol(&mut split, at);
    split.lengths
}

#[test]
fn inserted_symbol_joins_the_block_of_the_symbol_before_it() {
    let lengths = [2, 3, 4];
    // The first symbol joins the first block.
    assert_eq!(inserted(&lengths, 0), [3, 3, 4]);
    // After the last symbol of a block: that block.
    assert_eq!(inserted(&lengths, 2), [3, 3, 4]);
    assert_eq!(inserted(&lengths, 5), [2, 4, 4]);
    // Inside a block.
    assert_eq!(inserted(&lengths, 3), [2, 4, 4]);
    assert_eq!(inserted(&lengths, 6), [2, 3, 5]);
    // At the end, or past it: the last block.
    assert_eq!(inserted(&lengths, 9), [2, 3, 5]);
    assert_eq!(inserted(&lengths, 20), [2, 3, 5]);
    // An empty split gets one block of the new symbol.
    let mut empty = BlockSplit::default();
    insert_symbol(&mut empty, 0);
    assert_eq!(
        (empty.types, empty.lengths),
        (Vec::from([0]), Vec::from([1]))
    );
}

// SPDX-License-Identifier: MIT
//! Unit tests for the parent module.

use super::*;
use crate::shared::constants::NUM_LITERAL_SYMBOLS;
use crate::shared::histogram::HistogramLiteral;

/// Builds a histogram over the bytes of `data`.
fn histogram(data: &[u8]) -> HistogramLiteral {
    let mut histogram = HistogramLiteral::default();
    for &byte in data {
        histogram.add(usize::from(byte));
    }
    histogram
}

/// Clusters `input`, returning the histograms and the symbol map.
fn cluster(input: &[HistogramLiteral], max_histograms: usize) -> (Vec<HistogramLiteral>, Vec<u32>) {
    let mut arena = ClusterArena::default();
    let mut out = Vec::new();
    let mut symbols = Vec::new();
    cluster_histograms(
        input,
        ClusterLimits {
            data_size: NUM_LITERAL_SYMBOLS,
            max_histograms,
        },
        &mut arena,
        &mut out,
        &mut symbols,
    );
    (out, symbols)
}

#[test]
fn a_merge_that_pays_has_a_negative_cost_difference() {
    // Two clusters of one merging into one of two: the map gets shorter.
    assert!(cluster_cost_diff(1, 1) < 0.0);
    assert!(cluster_cost_diff(4, 4) < 0.0);
    // A cluster merging with nothing changes nothing.
    assert_eq!(cluster_cost_diff(0, 5), 0.0);
}

#[test]
fn pair_ordering_breaks_ties_on_the_index_span() {
    let near = HistogramPair {
        idx1: 0,
        idx2: 1,
        cost_combo: 0.0,
        cost_diff: -5.0,
    };
    let far = HistogramPair {
        idx1: 0,
        idx2: 9,
        cost_combo: 0.0,
        cost_diff: -5.0,
    };
    // Equal costs: the wider span is the worse pair.
    assert!(pair_is_less(&far, &near));
    assert!(!pair_is_less(&near, &far));

    let dearer = HistogramPair {
        cost_diff: -1.0,
        ..near
    };
    assert!(pair_is_less(&dearer, &near));
}

#[test]
fn identical_histograms_collapse_into_one() {
    let input = vec![histogram(b"aaaaaaaabbbbbbbb"); 6];
    let (out, symbols) = cluster(&input, 256);
    assert_eq!(out.len(), 1);
    assert_eq!(symbols, vec![0; 6]);
    // The survivor holds every count.
    assert_eq!(out[0].total_count, 16 * 6);
}

#[test]
fn unrelated_histograms_stay_apart() {
    let input = vec![
        histogram(&[0u8; 400]),
        histogram(&[128u8; 400]),
        histogram(&[255u8; 400]),
    ];
    let (out, symbols) = cluster(&input, 256);
    assert_eq!(out.len(), 3, "distinct histograms were merged");
    let mut sorted = symbols.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec![0, 1, 2]);
}

#[test]
fn the_histogram_limit_is_respected() {
    // Sixteen genuinely different histograms, capped at four.
    let input: Vec<HistogramLiteral> = (0..16u8)
        .map(|index| histogram(&vec![index * 16; 500]))
        .collect();
    let (out, symbols) = cluster(&input, 4);
    assert!(out.len() <= 4, "clustering kept {} histograms", out.len());
    assert!(symbols.iter().all(|&symbol| (symbol as usize) < out.len()));
}

#[test]
fn the_symbol_map_is_dense_and_first_use_ordered() {
    let input: Vec<HistogramLiteral> = (0..40u8)
        .map(|index| histogram(&vec![index * 6; 300]))
        .collect();
    let (out, symbols) = cluster(&input, 8);

    let mut next = 0u32;
    for &symbol in &symbols {
        assert!(symbol <= next, "symbol {symbol} appeared before {next}");
        if symbol == next {
            next += 1;
        }
    }
    assert_eq!(next as usize, out.len());
}

#[test]
fn every_count_survives_clustering() {
    let input: Vec<HistogramLiteral> = (0..30u8)
        .map(|index| histogram(&vec![index; 100 + usize::from(index)]))
        .collect();
    let before: usize = input.iter().map(|histogram| histogram.total_count).sum();
    let (out, _) = cluster(&input, 6);
    let after: usize = out.iter().map(|histogram| histogram.total_count).sum();
    assert_eq!(before, after);
}

#[test]
fn an_empty_histogram_merges_for_free() {
    let input = vec![
        histogram(&[7u8; 500]),
        HistogramLiteral::default(),
        histogram(&[7u8; 500]),
    ];
    let (out, _) = cluster(&input, 256);
    assert_eq!(out.len(), 1, "an empty histogram was kept apart");
}

#[test]
fn clustering_a_single_histogram_is_the_identity() {
    let input = vec![histogram(b"only one")];
    let (out, symbols) = cluster(&input, 256);
    assert_eq!(out.len(), 1);
    assert_eq!(symbols, vec![0]);
    assert_eq!(out[0].total_count, 8);
}

#[test]
fn the_arena_can_be_reused_without_changing_the_result() {
    let input: Vec<HistogramLiteral> = (0..20u8)
        .map(|index| histogram(&vec![index * 11; 400]))
        .collect();
    let other: Vec<HistogramLiteral> = (0..7u8).map(|index| histogram(&vec![index; 900])).collect();

    let (expected, expected_symbols) = cluster(&input, 5);

    let mut arena = ClusterArena::default();
    let mut out = Vec::new();
    let mut symbols = Vec::new();
    cluster_histograms(
        &other,
        ClusterLimits {
            data_size: NUM_LITERAL_SYMBOLS,
            max_histograms: 3,
        },
        &mut arena,
        &mut out,
        &mut symbols,
    );
    cluster_histograms(
        &input,
        ClusterLimits {
            data_size: NUM_LITERAL_SYMBOLS,
            max_histograms: 5,
        },
        &mut arena,
        &mut out,
        &mut symbols,
    );
    assert_eq!(symbols, expected_symbols);
    assert_eq!(out.len(), expected.len());
    for (left, right) in out.iter().zip(&expected) {
        assert_eq!(left.data, right.data);
        assert_eq!(left.total_count, right.total_count);
    }
}

#[test]
fn more_than_one_batch_still_clusters() {
    // Past sixty-four histograms the first pass runs in batches, and the
    // second pass has to reconcile them.
    let input: Vec<HistogramLiteral> = (0..200u32)
        .map(|index| histogram(&vec![(index % 5) as u8; 300]))
        .collect();
    let (out, symbols) = cluster(&input, 256);
    assert!(out.len() <= 5, "clustering kept {} histograms", out.len());
    assert!(symbols.iter().all(|&symbol| (symbol as usize) < out.len()));
}

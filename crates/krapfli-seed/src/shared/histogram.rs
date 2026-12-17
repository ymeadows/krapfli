// SPDX-License-Identifier: MIT
//! Symbol histograms and the entropy estimates the splitters decide on.
//!
//! Ports `c/enc/histogram.h`, `BrotliBitsEntropy` from `c/enc/bit_cost.c` and
//! `BrotliOptimizeHuffmanCountsForRle` from `c/enc/entropy_encode.c` of the
//! pinned reference (`google/brotli` v1.2.0, commit `028fb5a`).
//!
//! The estimates are floating point in the reference, and the block splitter
//! compares them directly, so the arithmetic has to stay bit-for-bit the same:
//! the same `FastLog2` table, the same accumulation order, the same "at least
//! one bit per symbol" floor.

use super::constants::{NUM_COMMAND_SYMBOLS, NUM_LITERAL_SYMBOLS};
use super::distance::NUM_HISTOGRAM_DISTANCE_SYMBOLS;
use super::fast_log::fast_log2;
use crate::cast::{u32_to_usize, usize_low_u32, usize_to_f64};
use crate::ix;

/// Occurrence counts over an alphabet of `N` symbols.
#[derive(Clone, Debug)]
pub(crate) struct Histogram<const N: usize> {
    /// Count per symbol.
    pub(crate) data: [u32; N],
    /// Sum of [`Histogram::data`].
    pub(crate) total_count: usize,
    /// What storing this histogram was last estimated to cost, in bits.
    ///
    /// Only the high-quality clusterer maintains this; every other caller
    /// leaves it at infinity. It lives here rather than beside the clusterer
    /// because the reference caches it on the histogram, and a merge that
    /// reused a stale value would pick a different cluster.
    pub(crate) bit_cost: f64,
}

impl<const N: usize> Histogram<N> {
    /// Forgets every symbol counted so far (`HistogramClear`).
    pub(crate) fn clear(&mut self) {
        self.data.fill(0);
        self.total_count = 0;
        self.bit_cost = f64::INFINITY;
    }

    /// Counts one occurrence of `symbol` (`HistogramAdd`).
    #[inline]
    pub(crate) fn add(&mut self, symbol: usize) {
        if let Some(count) = self.data.get_mut(symbol) {
            *count = count.saturating_add(1);
            self.total_count = self.total_count.saturating_add(1);
        }
    }

    /// Adds every count of `other` (`HistogramAddHistogram`).
    ///
    /// The cached bit cost is deliberately left alone: the reference recomputes
    /// it at the point of use rather than after every merge.
    pub(crate) fn add_histogram(&mut self, other: &Self) {
        self.total_count = self.total_count.saturating_add(other.total_count);
        for (mine, &theirs) in self.data.iter_mut().zip(other.data.iter()) {
            *mine = mine.saturating_add(theirs);
        }
    }

    /// Overwrites this histogram with the sum of `left` and `right`.
    ///
    /// The same counts, total and cached bit cost as cloning `left` and then
    /// [`Histogram::add_histogram`]-ing `right`, in one pass instead of two.
    pub(crate) fn set_sum(&mut self, left: &Self, right: &Self) {
        for ((mine, &left), &right) in self.data.iter_mut().zip(&left.data).zip(&right.data) {
            *mine = left.saturating_add(right);
        }
        self.total_count = left.total_count.saturating_add(right.total_count);
        self.bit_cost = left.bit_cost;
    }

    /// Counts every symbol of `values` (`HistogramAddVector`).
    pub(crate) fn add_vector<T: Copy + Into<usize>>(&mut self, values: &[T]) {
        self.total_count = self.total_count.saturating_add(values.len());
        for &value in values {
            if let Some(count) = self.data.get_mut(value.into()) {
                *count = count.saturating_add(1);
            }
        }
    }
}

impl<const N: usize> Default for Histogram<N> {
    /// Returns an empty histogram.
    fn default() -> Self {
        Self {
            data: [0u32; N],
            total_count: 0,
            bit_cost: f64::INFINITY,
        }
    }
}

/// Histogram over the literal alphabet.
pub(crate) type HistogramLiteral = Histogram<NUM_LITERAL_SYMBOLS>;

/// Histogram over the insert-and-copy command alphabet.
pub(crate) type HistogramCommand = Histogram<NUM_COMMAND_SYMBOLS>;

/// Histogram over the distance alphabet.
pub(crate) type HistogramDistance = Histogram<NUM_HISTOGRAM_DISTANCE_SYMBOLS>;

/// Returns the Shannon entropy of `population`, floored at one bit per symbol.
///
/// Mirrors `BrotliBitsEntropy`, including its two-at-a-time accumulation: the
/// order the terms are summed in changes the last bits of the result, and the
/// block splitter compares those results against thresholds.
pub(crate) fn bits_entropy(population: &[u32]) -> f64 {
    bits_entropy_of(population.iter().map(|&count| u32_to_usize(count)))
}

/// The shared accumulation of [`bits_entropy`] over `counts`.
///
/// The reference unrolls its loop by two, jumping into the middle for an odd
/// length; the subtractions still happen one count after another in order,
/// so a plain loop over the same counts produces the same double.
#[inline]
fn bits_entropy_of(counts: impl Iterator<Item = usize>) -> f64 {
    let mut sum = 0usize;
    let mut retval = 0f64;
    for count in counts {
        sum = sum.saturating_add(count);
        retval -= usize_to_f64(count) * fast_log2(count);
    }
    if sum != 0 {
        retval += usize_to_f64(sum) * fast_log2(sum);
    }
    if retval < usize_to_f64(sum) {
        // A prefix code cannot spend less than one bit on a symbol.
        retval = usize_to_f64(sum);
    }
    retval
}

/// Number of equal counts a run needs before it is worth a run-length code.
const STREAK_LIMIT: usize = 1240;

/// Rounds counts so the prefix code they produce is friendlier to run-length
/// coding.
///
/// Mirrors `BrotliOptimizeHuffmanCountsForRle`. It rewrites the histogram in
/// place: neighbouring counts that would produce nearly the same code length
/// are collapsed onto one value, which makes the code-length sequence
/// compressible even though it costs a fraction of a bit per symbol.
///
/// `good_for_rle` is scratch space of at least `length` bytes.
pub(crate) fn optimize_huffman_counts_for_rle(
    length: usize,
    counts: &mut [u32],
    good_for_rle: &mut [u8],
) {
    let mut nonzero_count = 0usize;
    let mut last = 0usize;
    let mut smallest = 1u32 << 30;
    let length = length.min(counts.len());
    super::scan::for_each_nonzero_u32(ix::head(counts, length), |i, count| {
        nonzero_count = nonzero_count.saturating_add(1);
        last = i;
        smallest = smallest.min(count);
    });
    if nonzero_count < 16 {
        return;
    }
    // Cut to the trimmed length once: every index below is then bounded by
    // the slice, and the run fills are single range writes.
    let counts = ix::head_mut(counts, last.saturating_add(1));

    if smallest < 4 && counts.len().saturating_sub(nonzero_count) < 6 {
        fill_isolated_zeros(counts);
    }
    if nonzero_count < 28 {
        return;
    }

    // Mark the runs that already code well, so they are not broken up.
    let good_for_rle = ix::head_mut(good_for_rle, counts.len());
    mark_good_runs(counts, good_for_rle);
    collapse_runs(counts, good_for_rle);
}

/// Turns every zero between two non-zero counts into a one.
#[inline]
fn fill_isolated_zeros(counts: &mut [u32]) {
    let inner_end = counts.len().saturating_sub(1);
    let mut previous_nonzero = counts.first().is_some_and(|&count| count != 0);
    for i in 1..inner_end {
        let next_nonzero = ix::at(counts, i.saturating_add(1)) != 0;
        let Some(slot) = counts.get_mut(i) else {
            break;
        };
        if previous_nonzero && *slot == 0 && next_nonzero {
            *slot = 1;
        }
        previous_nonzero = *slot != 0;
    }
}

/// Sets `good_for_rle` to one over every run of `counts` that already codes
/// well as a run-length code, and to zero elsewhere.
#[inline]
fn mark_good_runs(counts: &[u32], good_for_rle: &mut [u8]) {
    good_for_rle.fill(0);
    let mut i = 0usize;
    while let Some(&symbol) = counts.get(i) {
        let end = super::scan::run_end_u32(counts, i).max(i.saturating_add(1));
        let step = end.saturating_sub(i);
        if (symbol == 0 && step >= 5) || (symbol != 0 && step >= 7) {
            ix::sub_mut(good_for_rle, i..end).fill(1);
        }
        i = end;
    }
}

/// The 24.8 fixed-point limit a new stride starting at `i` is compared to.
#[inline]
fn stride_start_limit(counts: &[u32], i: usize) -> usize {
    let scaled = |offset: usize| u32_to_usize(ix::at(counts, i.saturating_add(offset)));
    if i.saturating_add(2) < counts.len() {
        (scaled(0)
            .saturating_add(scaled(1))
            .saturating_add(scaled(2))
            .saturating_mul(256)
            / 3)
        .saturating_add(420)
    } else if i < counts.len() {
        scaled(0).saturating_mul(256)
    } else {
        0
    }
}

/// Whether position `i` ends the stride being collapsed.
#[inline]
fn ends_stride(good_for_rle: &[u8], length: usize, i: usize, count_i: usize, limit: usize) -> bool {
    i == length
        || ix::at(good_for_rle, i) != 0
        || i
            .checked_sub(1)
            .is_some_and(|previous| ix::at(good_for_rle, previous) != 0)
        // The reference computes this in modular `size_t` arithmetic.
        || count_i
            .wrapping_mul(256)
            .wrapping_sub(limit)
            .wrapping_add(STREAK_LIMIT)
            >= 2 * STREAK_LIMIT
}

/// Overwrites a stride whose counts add up to `sum` with their rounded mean.
#[inline]
fn fill_stride(stride: &mut [u32], sum: usize) {
    // A run of zeros must not be promoted to ones; any other run keeps at
    // least a count of one.
    let count = if sum == 0 {
        0
    } else {
        sum.saturating_add(stride.len() / 2)
            .checked_div(stride.len())
            .unwrap_or(0)
            .max(1)
    };
    // The rounded mean of u32 counts, so it fits u32.
    stride.fill(usize_low_u32(count));
}

/// Replaces each stride of nearly equal counts that is not already a good run
/// with its rounded mean. The arithmetic is 24.8 fixed point.
#[inline]
fn collapse_runs(counts: &mut [u32], good_for_rle: &[u8]) {
    let length = counts.len();
    let mut stride = 0usize;
    let mut limit = stride_start_limit(counts, 0);
    let mut sum = 0usize;
    for i in 0..=length {
        let count_i = u32_to_usize(ix::at(counts, i));
        if ends_stride(good_for_rle, length, i, count_i, limit) {
            if stride >= 4 || (stride >= 3 && sum == 0) {
                fill_stride(ix::sub_mut(counts, i.saturating_sub(stride)..i), sum);
            }
            stride = 0;
            sum = 0;
            limit = stride_start_limit(counts, i);
        }
        stride = stride.saturating_add(1);
        if i != length {
            sum = sum.saturating_add(count_i);
            if stride >= 4 {
                limit = sum
                    .saturating_mul(256)
                    .saturating_add(stride / 2)
                    .checked_div(stride)
                    .unwrap_or(0);
            }
            if stride == 4 {
                limit = limit.saturating_add(120);
            }
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;
    use alloc::vec;
    use alloc::vec::Vec;

    #[test]
    fn a_histogram_counts_and_clears() {
        let mut histogram = HistogramLiteral::default();
        assert_eq!(histogram.total_count, 0);
        histogram.add(7);
        histogram.add(7);
        histogram.add(9);
        assert_eq!(histogram.data[7], 2);
        assert_eq!(histogram.data[9], 1);
        assert_eq!(histogram.total_count, 3);
        histogram.clear();
        assert_eq!(histogram.total_count, 0);
        assert!(histogram.data.iter().all(|&count| count == 0));
    }

    #[test]
    fn histograms_add_elementwise() {
        let mut left = HistogramCommand::default();
        let mut right = HistogramCommand::default();
        left.add(1);
        right.add(1);
        right.add(700);
        left.add_histogram(&right);
        assert_eq!(left.data[1], 2);
        assert_eq!(left.data[700], 1);
        assert_eq!(left.total_count, 3);
    }

    #[test]
    fn a_set_sum_matches_cloning_then_adding() {
        let mut left = HistogramCommand::default();
        let mut right = HistogramCommand::default();
        left.add(1);
        left.add(3);
        left.bit_cost = 12.5;
        right.add(1);
        right.add(700);
        right.bit_cost = 3.0;
        let mut expected = left.clone();
        expected.add_histogram(&right);

        let mut sum = HistogramCommand::default();
        sum.add(5);
        sum.set_sum(&left, &right);
        assert_eq!(sum.data, expected.data);
        assert_eq!(sum.total_count, 4);
        assert_eq!(sum.bit_cost.to_bits(), expected.bit_cost.to_bits());
    }

    #[test]
    fn a_symbol_outside_the_alphabet_is_ignored() {
        let mut histogram = HistogramLiteral::default();
        histogram.add(256);
        assert_eq!(histogram.total_count, 0);
    }

    #[test]
    fn entropy_of_a_uniform_histogram_is_its_log() {
        let population = [4u32; 16];
        // Sixty-four symbols over sixteen equally likely values: four bits
        // each.
        assert!((bits_entropy(&population) - 256.0).abs() < 1e-9);
    }

    #[test]
    fn entropy_never_falls_below_one_bit_per_symbol() {
        let population = [100u32, 0, 0, 0];
        assert_eq!(bits_entropy(&population), 100.0);
        assert_eq!(bits_entropy(&[0u32; 8]), 0.0);
    }

    #[test]
    fn entropy_handles_odd_and_even_lengths() {
        let odd = [1u32, 1, 1];
        let even = [1u32, 1, 1, 0];
        assert_eq!(bits_entropy(&odd), bits_entropy(&even));
    }

    #[test]
    fn rle_optimisation_leaves_small_histograms_alone() {
        let mut counts = [0u32; 256];
        for (index, count) in counts.iter_mut().enumerate().take(10) {
            *count = index as u32 + 1;
        }
        let original = counts;
        let mut scratch = [0u8; 256];
        optimize_huffman_counts_for_rle(256, &mut counts, &mut scratch);
        assert_eq!(counts, original);
    }

    #[test]
    fn rle_optimisation_collapses_a_long_flat_run() {
        let mut counts = [0u32; 256];
        for (index, count) in counts.iter_mut().enumerate() {
            *count = 100 + (index as u32 % 3);
        }
        let mut scratch = [0u8; 256];
        optimize_huffman_counts_for_rle(256, &mut counts, &mut scratch);
        // The neighbouring counts are close enough to be merged onto one
        // value, which is what makes the code lengths run-length codable.
        let distinct: std::collections::BTreeSet<u32> = counts.iter().copied().collect();
        assert!(distinct.len() < 3, "counts were left as {distinct:?}");
        assert!(counts.iter().all(|&count| count > 0));
    }

    #[test]
    fn rle_optimisation_fills_single_zero_gaps() {
        // Two isolated zeros between small counts: cheaper to spend a bit on
        // them than to break the run of equal code lengths.
        let mut counts = [1u32; 40];
        counts[5] = 0;
        counts[15] = 0;
        let mut scratch = [0u8; 40];
        optimize_huffman_counts_for_rle(40, &mut counts, &mut scratch);
        assert!(counts.iter().all(|&count| count > 0));
    }

    #[test]
    fn rle_optimisation_returns_early_for_a_sparse_histogram() {
        // Sixteen to twenty-seven used symbols: enough to look at, not enough
        // to be worth reshaping.
        let mut counts = [0u32; 256];
        for (index, count) in counts.iter_mut().enumerate().take(20) {
            *count = 10 * (index as u32 + 1);
        }
        let original = counts;
        let mut scratch = [0u8; 256];
        optimize_huffman_counts_for_rle(256, &mut counts, &mut scratch);
        assert_eq!(counts, original);
    }

    #[test]
    fn rle_optimisation_preserves_a_long_zero_run() {
        // A zero run of five or more already codes well, so it is marked and
        // left alone rather than being merged into its neighbours.
        let mut counts = [0u32; 256];
        for count in counts.iter_mut().take(30) {
            *count = 100;
        }
        for count in counts.iter_mut().take(70).skip(40) {
            *count = 100;
        }
        let mut scratch = [0u8; 256];
        optimize_huffman_counts_for_rle(256, &mut counts, &mut scratch);
        assert!(
            counts[30..40].iter().all(|&count| count == 0),
            "the zero run was filled in: {:?}",
            &counts[25..45]
        );
    }

    #[test]
    fn rle_optimisation_keeps_an_all_zero_histogram_empty() {
        let mut counts = [0u32; 256];
        let mut scratch = [0u8; 256];
        optimize_huffman_counts_for_rle(256, &mut counts, &mut scratch);
        assert!(counts.iter().all(|&count| count == 0));
    }

    /// `BrotliOptimizeHuffmanCountsForRle` transcribed index by index, the
    /// oracle for the sliced implementation.
    fn reference_optimize(length: usize, counts: &mut [u32], good_for_rle: &mut [u8]) {
        let nonzero_count = counts[..length].iter().filter(|&&count| count != 0).count();
        if nonzero_count < 16 {
            return;
        }
        let mut length = length;
        while length != 0 && counts[length - 1] == 0 {
            length -= 1;
        }
        if length == 0 {
            return;
        }
        let nonzeros = counts[..length].iter().filter(|&&count| count != 0).count();
        let smallest_nonzero = counts[..length]
            .iter()
            .filter(|&&count| count != 0)
            .fold(1u32 << 30, |smallest, &count| smallest.min(count));
        if nonzeros < 5 {
            return;
        }
        if smallest_nonzero < 4 && length - nonzeros < 6 {
            for i in 1..length - 1 {
                if counts[i - 1] != 0 && counts[i] == 0 && counts[i + 1] != 0 {
                    counts[i] = 1;
                }
            }
        }
        if nonzeros < 28 {
            return;
        }
        for flag in &mut good_for_rle[..length] {
            *flag = 0;
        }
        let mut symbol = counts[0];
        let mut step = 0usize;
        for i in 0..=length {
            if i == length || counts[i] != symbol {
                if (symbol == 0 && step >= 5) || (symbol != 0 && step >= 7) {
                    for k in 0..step {
                        good_for_rle[i - k - 1] = 1;
                    }
                }
                step = 1;
                if i != length {
                    symbol = counts[i];
                }
            } else {
                step += 1;
            }
        }
        let mut stride = 0usize;
        let mut limit =
            256 * (counts[0] as usize + counts[1] as usize + counts[2] as usize) / 3 + 420;
        let mut sum = 0usize;
        for i in 0..=length {
            let count_i = if i < length { counts[i] as usize } else { 0 };
            if i == length
                || good_for_rle[i] != 0
                || (i != 0 && good_for_rle[i - 1] != 0)
                || (256 * count_i)
                    .wrapping_sub(limit)
                    .wrapping_add(STREAK_LIMIT)
                    >= 2 * STREAK_LIMIT
            {
                if stride >= 4 || (stride >= 3 && sum == 0) {
                    let mut count = ((sum + stride / 2) / stride).max(1);
                    if sum == 0 {
                        count = 0;
                    }
                    for k in 0..stride {
                        counts[i - k - 1] = count as u32;
                    }
                }
                stride = 0;
                sum = 0;
                limit = if i + 2 < length {
                    256 * (counts[i] as usize + counts[i + 1] as usize + counts[i + 2] as usize) / 3
                        + 420
                } else if i < length {
                    256 * counts[i] as usize
                } else {
                    0
                };
            }
            stride += 1;
            if i != length {
                sum += count_i;
                if stride >= 4 {
                    limit = (256 * sum + stride / 2) / stride;
                }
                if stride == 4 {
                    limit += 120;
                }
            }
        }
    }

    #[test]
    fn rle_optimization_matches_the_reference_on_random_histograms() {
        // Histograms built from runs of zeros, repeats, small and large counts
        // reach every branch: trailing-zero trimming, isolated-zero filling,
        // marked runs, and strides collapsed to zero, one and an average.
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move |bound: u32| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % u64::from(bound)) as u32
        };
        for case in 0..4000 {
            let length = [64usize, 256, 704, 26, 40][case % 5];
            let mut counts = Vec::with_capacity(length + 8);
            while counts.len() < length + 8 {
                let run = 1 + next(12) as usize;
                let value = match next(6) {
                    0 | 1 => 0,
                    2 => 1 + next(3),
                    3 => 50 + next(8),
                    4 => next(2000),
                    _ => next(70_000),
                };
                for _ in 0..run {
                    counts.push(if next(5) == 0 { value + next(3) } else { value });
                }
            }
            counts.truncate(length + 8);
            let mut expected = counts.clone();
            let mut scratch = vec![0xAAu8; length + 8];
            let mut expected_scratch = scratch.clone();
            reference_optimize(length, &mut expected, &mut expected_scratch);
            optimize_huffman_counts_for_rle(length, &mut counts, &mut scratch);
            assert_eq!(counts, expected, "case {case}, length {length}");
        }
    }
}

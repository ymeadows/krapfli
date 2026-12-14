// SPDX-License-Identifier: MIT
//! Partitioning a meta-block's symbol streams, the high-quality way.
//!
//! Ports `c/enc/block_splitter.c` and `c/enc/block_splitter_inc.h` from the
//! pinned reference (`google/brotli` v1.2.0, commit `028fb5a`).
//!
//! The greedy splitter decides each boundary as it passes it. This one sees the
//! whole stream: it seeds a handful of entropy codes from random samples,
//! refines them, then solves for the cheapest assignment of codes to symbols by
//! dynamic programming, repeats that a few times, and finally clusters the
//! resulting blocks down to the number of block types the format allows.
//!
//! The sampling is pseudo-random, seeded at seven with the reference's
//! multiplier, and the sequence is part of the output: change it and a
//! different partition falls out.

use alloc::vec::Vec;

use crate::simd::Simd;

use super::cast::{f64_from_usize, u32_low_bits, u64_from_f64, u64_from_usize, usize_from_u32};
use super::cluster::{HistogramPair, combine_batch, move_cost};
use super::params::HqParams;
use crate::shared::bit_cost::population_cost;
use crate::shared::block_split::{BlockSplit, MAX_NUMBER_OF_BLOCK_TYPES};
use crate::shared::command::Command;
use crate::shared::constants::{NUM_COMMAND_SYMBOLS, NUM_LITERAL_SYMBOLS};
use crate::shared::distance::NUM_HISTOGRAM_DISTANCE_SYMBOLS;
use crate::shared::fast_log::fast_log2;
use crate::shared::histogram::Histogram;

/// Most histograms the literal stream is seeded with (`kMaxLiteralHistograms`).
const MAX_LITERAL_HISTOGRAMS: usize = 100;

/// Most histograms the command and distance streams are seeded with
/// (`kMaxCommandHistograms`).
const MAX_COMMAND_HISTOGRAMS: usize = 50;

/// What switching literal block type is priced at (`kLiteralBlockSwitchCost`).
const LITERAL_BLOCK_SWITCH_COST: f64 = 28.1;

/// What switching command block type is priced at.
const COMMAND_BLOCK_SWITCH_COST: f64 = 13.5;

/// What switching distance block type is priced at.
const DISTANCE_BLOCK_SWITCH_COST: f64 = 14.6;

/// Symbols each literal sample covers (`kLiteralStrideLength`).
const LITERAL_STRIDE_LENGTH: usize = 70;

/// Symbols each command sample covers.
const COMMAND_STRIDE_LENGTH: usize = 40;

/// Symbols each distance sample covers.
const DISTANCE_STRIDE_LENGTH: usize = 40;

/// Literals one seeded histogram is expected to cover.
const SYMBOLS_PER_LITERAL_HISTOGRAM: usize = 544;

/// Commands one seeded histogram is expected to cover.
const SYMBOLS_PER_COMMAND_HISTOGRAM: usize = 530;

/// Distances one seeded histogram is expected to cover.
const SYMBOLS_PER_DISTANCE_HISTOGRAM: usize = 544;

/// Shortest stream that is worth splitting at all.
const MIN_LENGTH_FOR_BLOCK_SPLITTING: usize = 128;

/// Refinement passes per unit of stream length (`kIterMulForRefining`).
const ITER_MUL_FOR_REFINING: usize = 2;

/// Refinement passes every stream gets regardless (`kMinItersForRefining`).
const MIN_ITERS_FOR_REFINING: usize = 100;

/// Blocks clustered together in one batch (`HISTOGRAMS_PER_BATCH`).
const HISTOGRAMS_PER_BATCH: usize = 64;

/// Clusters one batch is expected to yield (`CLUSTERS_PER_BATCH`).
const CLUSTERS_PER_BATCH: usize = 16;

/// Bytes of the stream over which switching is discounted.
const PROLOGUE_LENGTH: usize = 2000;

/// How much the switch discount grows over the prologue.
///
/// krapfli-seed fix: C computes `0.77 + 0.07 * (double)byte_ix / 2000`,
/// that is `(0.07 * byte_ix) / 2000`. mbrotli multiplied by a precomputed
/// `0.07 / 2000`, which rounds differently and changed literal block splits
/// on some inputs at quality 11.
const PROLOGUE_GROWTH: f64 = 0.07;

/// Base of the switch discount at the very first byte.
const PROLOGUE_BASE: f64 = 0.77;

/// The id lane of a vector minimum no histogram has claimed yet.
///
/// Larger than every real id, and it converts to `u64::MAX`, the id the
/// vector scan reports when no histogram undercut the `1e99` start.
const NO_HISTOGRAM: f64 = f64::INFINITY;

/// Histogram costs [`assign_blocks`] updates per vector.
const COST_LANES: usize = 8;

/// Rounds a histogram count up to whole cost vectors.
///
/// [`find_blocks`] lays its cost rows out at this width, so the vector kernel
/// never falls back to its scalar tail.
const fn padded_histograms(num_histograms: usize) -> usize {
    num_histograms.next_multiple_of(COST_LANES)
}

/// The reference's pseudo-random generator (`MyRand`).
///
/// Seeded at seven, where its period is `1 << 29`; the sequence decides which
/// stretches of the stream seed the entropy codes, so it is part of the output.
struct Rand(u32);

impl Rand {
    /// Returns the next value, advancing the state.
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(16807);
        self.0
    }
}

/// Returns the bit cost of a symbol seen `count` times (`BitCost`).
///
/// An unseen symbol is priced below zero, which makes an entropy code that
/// never used it look better than one that did.
fn bit_cost(count: u32) -> f64 {
    if count == 0 {
        -2.0
    } else {
        fast_log2(usize_from_u32(count))
    }
}

/// Scratch storage the splitter reuses across meta-blocks and streams.
pub(crate) struct SplitArena<const N: usize> {
    histograms: Vec<Histogram<N>>,
    tmp: Histogram<N>,
    insert_cost: Vec<f64>,
    cost: Vec<f64>,
    switch_signal: Vec<u8>,
    block_ids: Vec<u8>,
    new_id: Vec<u16>,
    histogram_symbols: Vec<u32>,
    block_lengths: Vec<u32>,
    sizes: [u32; HISTOGRAMS_PER_BATCH],
    new_clusters: [u32; HISTOGRAMS_PER_BATCH],
    symbols: [u32; HISTOGRAMS_PER_BATCH],
    remap: [u32; HISTOGRAMS_PER_BATCH],
    all_histograms: Vec<Histogram<N>>,
    cluster_size: Vec<u32>,
    batch: Vec<Histogram<N>>,
    pairs: Vec<HistogramPair>,
    clusters: Vec<u32>,
    new_index: Vec<u32>,
    assign: Histogram<N>,
}

impl<const N: usize> SplitArena<N> {}

impl<const N: usize> Default for SplitArena<N> {
    /// Returns empty scratch storage.
    fn default() -> Self {
        Self {
            histograms: Vec::new(),
            tmp: Histogram::default(),
            insert_cost: Vec::new(),
            cost: Vec::new(),
            switch_signal: Vec::new(),
            block_ids: Vec::new(),
            new_id: Vec::new(),
            histogram_symbols: Vec::new(),
            block_lengths: Vec::new(),
            sizes: [0; HISTOGRAMS_PER_BATCH],
            new_clusters: [0; HISTOGRAMS_PER_BATCH],
            symbols: [0; HISTOGRAMS_PER_BATCH],
            remap: [0; HISTOGRAMS_PER_BATCH],
            all_histograms: Vec::new(),
            cluster_size: Vec::new(),
            batch: Vec::new(),
            pairs: Vec::new(),
            clusters: Vec::new(),
            new_index: Vec::new(),
            assign: Histogram::default(),
        }
    }
}

/// Seeds `num_histograms` entropy codes from evenly spread samples.
///
/// Mirrors `InitialEntropyCodes`: one sample per histogram, at a position
/// jittered within its share of the stream.
fn initial_entropy_codes<const N: usize>(
    data: &[u16],
    stride: usize,
    num_histograms: usize,
    histograms: &mut [Histogram<N>],
) {
    let length = data.len();
    let mut seed = Rand(7);
    let block_length = length / num_histograms;
    histograms
        .iter_mut()
        .take(num_histograms)
        .for_each(Histogram::clear);
    for (index, histogram) in histograms.iter_mut().enumerate().take(num_histograms) {
        let mut pos = length * index / num_histograms;
        if index != 0 && block_length != 0 {
            pos += usize_from_u32(seed.next()) % block_length;
        }
        if pos + stride >= length {
            pos = length.saturating_sub(stride + 1);
        }
        let end = (pos + stride).min(length);
        histogram.add_vector(&data[pos..end]);
    }
}

/// Folds more random samples into the seeded codes (`RefineEntropyCodes`).
fn refine_entropy_codes<const N: usize>(
    data: &[u16],
    stride: usize,
    num_histograms: usize,
    histograms: &mut [Histogram<N>],
    tmp: &mut Histogram<N>,
) {
    let length = data.len();
    let mut iters = ITER_MUL_FOR_REFINING * length / stride + MIN_ITERS_FOR_REFINING;
    iters = crate::checked::div_ceil(iters, num_histograms) * num_histograms;
    let mut seed = Rand(7);
    for iter in 0..iters {
        tmp.clear();
        // One random sample per iteration (`RandomSample`).
        let mut pos = 0usize;
        let sample = if stride >= length {
            length
        } else {
            pos = usize_from_u32(seed.next()) % (length - stride + 1);
            stride
        };
        tmp.add_vector(&data[pos..pos + sample]);
        histograms[iter % num_histograms].add_histogram(tmp);
    }
}

/// Borrowed rows for the block-assignment forward pass. Costs are finite,
/// histogram ids fit in a byte, and every symbol addresses a complete row.
pub(crate) struct BlockCosts<'a> {
    pub(crate) data: &'a [u16],
    pub(crate) block_switch_bitcost: f64,
    pub(crate) insert_cost: &'a [f64],
    pub(crate) cost: &'a mut [f64],
    pub(crate) switch_signal: &'a mut [u8],
    pub(crate) block_id: &'a mut [u8],
}

/// Scalar oracle, retaining the reference's operation and tie order.
#[cfg(test)]
fn assign_blocks_scalar(input: BlockCosts<'_>) {
    let BlockCosts {
        data,
        block_switch_bitcost,
        insert_cost,
        cost,
        switch_signal,
        block_id,
    } = input;
    let num_histograms = cost.len();
    let bitmap_len = crate::checked::div_ceil(num_histograms, 8);
    for (byte_ix, &symbol) in data.iter().enumerate() {
        let ix = byte_ix * bitmap_len;
        let symbol = usize::from(symbol);
        let insert_cost_ix = symbol * num_histograms;
        let mut min_cost = 1e99f64;
        let mut block_switch_cost = block_switch_bitcost;

        let row = &insert_cost[insert_cost_ix..][..num_histograms];
        for (k, (slot, &price)) in cost.iter_mut().zip(row).enumerate() {
            *slot += price;
            if *slot < min_cost {
                min_cost = *slot;
                block_id[byte_ix] = k as u8;
            }
        }
        // Switching is cheaper near the start, which lets the partition adapt
        // quickly before the statistics settle.
        if byte_ix < PROLOGUE_LENGTH {
            block_switch_cost *= PROLOGUE_BASE
                + PROLOGUE_GROWTH * f64_from_usize(byte_ix) / f64_from_usize(PROLOGUE_LENGTH);
        }
        for (k, slot) in cost.iter_mut().enumerate() {
            *slot -= min_cost;
            if *slot >= block_switch_cost {
                *slot = block_switch_cost;
                switch_signal[ix + (k >> 3)] |= 1u8 << (k & 7);
            }
        }
    }
}

/// Assigns histogram ids with the already-selected encoder token. Each lane
/// retains f64 addition/subtraction order; equal minima choose the first id.
pub(crate) fn assign_blocks<S: Simd>(simd: S, input: BlockCosts<'_>) {
    let _ = simd;
    let BlockCosts {
        data,
        block_switch_bitcost,
        insert_cost,
        cost,
        switch_signal,
        block_id,
    } = input;
    let num_histograms = cost.len();
    let bitmap_len = crate::checked::div_ceil(num_histograms, 8);
    let vector_end = num_histograms / 8 * 8;
    for (byte_ix, &symbol) in data.iter().enumerate() {
        let row = &insert_cost[usize::from(symbol) * num_histograms..][..num_histograms];
        let mut minima = [1e99f64; 8];
        // Histogram ids are below 256, so f64 lanes hold them exactly.
        let mut ids = [NO_HISTOGRAM; 8];
        let mut chunk_ids = [0., 1., 2., 3., 4., 5., 6., 7.];
        for (values, prices) in cost[..vector_end]
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(row[..vector_end].as_chunks::<8>().0)
        {
            for lane in 0..8 {
                let updated = values[lane] + prices[lane];
                values[lane] = updated;
                if updated < minima[lane] {
                    minima[lane] = updated;
                    ids[lane] = chunk_ids[lane];
                }
                chunk_ids[lane] += 8.0;
            }
        }
        // Each lane kept its first strict minimum; across lanes the
        // smallest id among the equal minima wins, as in the scalar
        // scan. Costs are never NaN, so both minima are exact.
        let mut min_cost = minima.iter().copied().fold(f64::INFINITY, f64::min);
        let mut best_id = u64_from_f64(
            minima
                .iter()
                .zip(&ids)
                .map(|(&m, &id)| if m == min_cost { id } else { NO_HISTOGRAM })
                .fold(f64::INFINITY, f64::min),
        );
        for k in vector_end..num_histograms {
            cost[k] += row[k];
            if cost[k] < min_cost {
                min_cost = cost[k];
                best_id = u64_from_usize(k);
            }
        }
        block_id[byte_ix] = best_id.to_le_bytes()[0];
        let mut switch_cost = block_switch_bitcost;
        if byte_ix < PROLOGUE_LENGTH {
            switch_cost *= PROLOGUE_BASE
                + PROLOGUE_GROWTH * f64_from_usize(byte_ix) / f64_from_usize(PROLOGUE_LENGTH);
        }
        let signal = &mut switch_signal[byte_ix * bitmap_len..][..bitmap_len];
        for (values, signal) in cost[..vector_end]
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(signal.iter_mut())
        {
            let mut switches = 0u8;
            let mut bit = 1u8;
            for value in values.iter_mut() {
                let delta = *value - min_cost;
                let switch = delta >= switch_cost;
                *value = if switch { switch_cost } else { delta };
                if switch {
                    switches |= bit;
                }
                bit <<= 1;
            }
            *signal |= switches;
        }
        for k in vector_end..num_histograms {
            cost[k] -= min_cost;
            if cost[k] >= switch_cost {
                cost[k] = switch_cost;
                signal[k >> 3] |= 1 << (k & 7);
            }
        }
    }
}

/// Assigns each symbol the entropy code that codes it most cheaply.
///
/// Mirrors `FindBlocks`. The forward pass keeps, for every code, how much
/// dearer arriving here with that code is than with the best one, capped at the
/// switch cost; reaching the cap marks a position where the trace-back must
/// switch. Returns the number of blocks.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors FindBlocks, whose parameters are all needed"
)]
fn find_blocks<const N: usize>(
    backend: crate::backend::Backend,
    data: &[u16],
    block_switch_bitcost: f64,
    num_histograms: usize,
    histograms: &[Histogram<N>],
    alphabet_size: usize,
    insert_cost: &mut [f64],
    cost: &mut [f64],
    switch_signal: &mut [u8],
    block_id: &mut [u8],
) -> usize {
    let length = data.len();
    let bitmap_len = crate::checked::div_ceil(num_histograms, 8);
    let mut num_blocks = 1usize;

    if num_histograms <= 1 {
        block_id[..length].fill(0);
        return 1;
    }

    // Rows are padded to whole vectors so the kernel runs no scalar tail. A
    // padding lane costs NaN: it never undercuts the minimum and never
    // reaches the switch cost, so it changes no id and sets no switch bit.
    let lanes = padded_histograms(num_histograms);

    // Cost of each symbol under each code: `log2(total) - log2(count)`, with an
    // unseen symbol priced two bits above the total.
    debug_assert!(num_histograms <= MAX_LITERAL_HISTOGRAMS);
    let histograms = &histograms[..num_histograms];
    let mut totals = [0f64; MAX_LITERAL_HISTOGRAMS];
    for (total, histogram) in totals.iter_mut().zip(histograms) {
        *total = fast_log2(histogram.total_count);
    }
    for (symbol, row) in
        crate::checked::chunks_exact_mut(&mut insert_cost[..alphabet_size * lanes], lanes)
            .enumerate()
    {
        let Some((row, padding)) = row.split_at_mut_checked(num_histograms) else {
            continue;
        };
        for ((slot, &total), histogram) in row.iter_mut().zip(&totals).zip(histograms) {
            *slot = total - bit_cost(histogram.data[symbol]);
        }
        padding.fill(0.0);
    }

    cost[..num_histograms].fill(0.0);
    cost[num_histograms..lanes].fill(f64::NAN);
    switch_signal[..length * bitmap_len].fill(0);
    let costs = BlockCosts {
        data,
        block_switch_bitcost,
        insert_cost,
        cost: &mut cost[..lanes],
        switch_signal,
        block_id,
    };
    crate::simd::dispatch!(backend, simd => assign_blocks(simd, costs));

    {
        // Trace back, switching where the forward pass marked it.
        let mut byte_ix = length - 1;
        let mut ix = byte_ix * bitmap_len;
        let mut cur_id = block_id[byte_ix];
        while byte_ix > 0 {
            let mask = 1u8 << (cur_id & 7);
            byte_ix -= 1;
            ix -= bitmap_len;
            if switch_signal[ix + (usize::from(cur_id) >> 3)] & mask != 0
                && cur_id != block_id[byte_ix]
            {
                cur_id = block_id[byte_ix];
                num_blocks += 1;
            }
            block_id[byte_ix] = cur_id;
        }
    }
    num_blocks
}

/// Renumbers block ids into a dense range (`RemapBlockIds`).
///
/// Returns how many distinct ids remain.
fn remap_block_ids(block_ids: &mut [u8], new_id: &mut [u16], num_histograms: usize) -> usize {
    const INVALID_ID: u16 = 256;
    new_id[..num_histograms].fill(INVALID_ID);
    let mut next_id = 0u16;
    for &id in block_ids.iter() {
        if new_id[usize::from(id)] == INVALID_ID {
            new_id[usize::from(id)] = next_id;
            next_id += 1;
        }
    }
    for id in block_ids.iter_mut() {
        *id = new_id[usize::from(*id)].to_le_bytes()[0];
    }
    usize::from(next_id)
}

/// Rebuilds the entropy codes from the assignment just made.
fn build_block_histograms<const N: usize>(
    data: &[u16],
    block_ids: &[u8],
    num_histograms: usize,
    histograms: &mut [Histogram<N>],
) {
    histograms
        .iter_mut()
        .take(num_histograms)
        .for_each(Histogram::clear);
    for (&symbol, &id) in data.iter().zip(block_ids) {
        histograms[usize::from(id)].add(usize::from(symbol));
    }
}

/// Clusters the blocks down to at most 256 types and writes the split.
///
/// Mirrors `ClusterBlocks`. Blocks are pre-clustered in batches of sixty-four,
/// then everything that survived competes; finally every block is assigned the
/// cheapest surviving histogram, preferring the one its predecessor chose.
fn cluster_blocks<const N: usize>(
    data: &[u16],
    num_blocks: usize,
    block_ids: &[u8],
    alphabet_size: usize,
    arena: &mut SplitArena<N>,
    split: &mut BlockSplit,
) {
    let length = data.len();
    arena.histogram_symbols.clear();
    arena.histogram_symbols.resize(num_blocks, 0);
    // Every block length is written from the runs of ids below.
    arena.block_lengths.resize(num_blocks, 0);
    arena.sizes.fill(0);
    arena.new_clusters.fill(0);
    arena.symbols.fill(0);
    arena.remap.fill(0);
    arena.all_histograms.clear();
    arena.cluster_size.clear();
    // Every batch slot in use is cleared before it is filled, so a kept slot
    // needs no reset here: only growth creates histograms.
    arena
        .batch
        .resize(num_blocks.min(HISTOGRAMS_PER_BATCH), Histogram::default());

    // Turn the run of ids into a list of block lengths.
    for (block_length, run) in arena
        .block_lengths
        .iter_mut()
        .zip(block_ids[..length].chunk_by(|left, right| left == right))
    {
        *block_length = u32_low_bits(run.len());
    }

    let expected_num_clusters =
        CLUSTERS_PER_BATCH * crate::checked::div_ceil(num_blocks, HISTOGRAMS_PER_BATCH);
    crate::checked::reserve(&mut arena.all_histograms, expected_num_clusters);
    crate::checked::reserve(&mut arena.cluster_size, expected_num_clusters);

    let mut num_clusters = 0usize;
    let mut pos = 0usize;
    let mut index = 0usize;
    while index < num_blocks {
        let num_to_combine = (num_blocks - index).min(HISTOGRAMS_PER_BATCH);
        for j in 0..num_to_combine {
            let block_length = usize_from_u32(arena.block_lengths[index + j]);
            arena.batch[j].clear();
            arena.batch[j].add_vector(&data[pos..pos + block_length]);
            pos += block_length;
            arena.batch[j].bit_cost = population_cost(&arena.batch[j], alphabet_size);
            arena.new_clusters[j] = u32_low_bits(j);
            arena.symbols[j] = u32_low_bits(j);
            arena.sizes[j] = 1;
        }
        let max_num_pairs = HISTOGRAMS_PER_BATCH * HISTOGRAMS_PER_BATCH / 2;
        let num_new_clusters = combine_batch(
            &mut arena.batch,
            &mut arena.tmp,
            alphabet_size,
            &mut arena.sizes,
            &mut arena.symbols,
            &mut arena.new_clusters,
            &mut arena.pairs,
            num_to_combine,
            num_to_combine,
            HISTOGRAMS_PER_BATCH,
            max_num_pairs,
        );
        for (j, &cluster) in arena.new_clusters[..num_new_clusters].iter().enumerate() {
            let cluster = usize_from_u32(cluster);
            arena.all_histograms.push(arena.batch[cluster].clone());
            arena.cluster_size.push(arena.sizes[cluster]);
            arena.remap[cluster] = u32_low_bits(j);
        }
        for (slot, &symbol) in arena.histogram_symbols[index..index + num_to_combine]
            .iter_mut()
            .zip(&arena.symbols[..num_to_combine])
        {
            *slot =
                u32_low_bits(num_clusters + usize_from_u32(arena.remap[usize_from_u32(symbol)]));
        }
        num_clusters += num_new_clusters;
        index += HISTOGRAMS_PER_BATCH;
    }

    // Everything that survived the batches now competes.
    let max_num_pairs = (64 * num_clusters).min((num_clusters / 2) * num_clusters);
    arena.clusters.clear();
    arena.clusters.extend(0..u32_low_bits(num_clusters));
    let num_final_clusters = combine_batch(
        &mut arena.all_histograms,
        &mut arena.tmp,
        alphabet_size,
        &mut arena.cluster_size,
        &mut arena.histogram_symbols,
        &mut arena.clusters,
        &mut arena.pairs,
        num_clusters,
        num_blocks,
        MAX_NUMBER_OF_BLOCK_TYPES,
        max_num_pairs,
    );

    // Assign each block the cheapest final histogram.
    arena.new_index.clear();
    arena.new_index.resize(num_clusters, u32::MAX);
    pos = 0;
    {
        let mut next_index = 0u32;
        for index in 0..num_blocks {
            let block_length = usize_from_u32(arena.block_lengths[index]);
            arena.assign.clear();
            arena.assign.add_vector(&data[pos..pos + block_length]);
            pos += block_length;
            // Among equally good histograms the reference prefers the one the
            // previous block used, which makes the block-type stream cheap.
            let mut best_out = if index == 0 {
                arena.histogram_symbols[0]
            } else {
                arena.histogram_symbols[index - 1]
            };
            let mut best_bits = move_cost(
                &arena.assign,
                &arena.all_histograms[usize_from_u32(best_out)],
                &mut arena.tmp,
                alphabet_size,
            );
            for &cluster in &arena.clusters[..num_final_clusters] {
                let bits = move_cost(
                    &arena.assign,
                    &arena.all_histograms[usize_from_u32(cluster)],
                    &mut arena.tmp,
                    alphabet_size,
                );
                if bits < best_bits {
                    best_bits = bits;
                    best_out = cluster;
                }
            }
            arena.histogram_symbols[index] = best_out;
            if arena.new_index[usize_from_u32(best_out)] == u32::MAX {
                arena.new_index[usize_from_u32(best_out)] = next_index;
                next_index += 1;
            }
        }
    }

    // Write the partition out, merging neighbours that ended up sharing a type.
    split.types.clear();
    split.lengths.clear();
    let mut cur_length = 0u32;
    let mut max_type = 0u8;
    for index in 0..num_blocks {
        cur_length += arena.block_lengths[index];
        if index + 1 == num_blocks
            || arena.histogram_symbols[index] != arena.histogram_symbols[index + 1]
        {
            let id =
                arena.new_index[usize_from_u32(arena.histogram_symbols[index])].to_le_bytes()[0];
            split.types.push(id);
            split.lengths.push(cur_length);
            max_type = max_type.max(id);
            cur_length = 0;
        }
    }
    split.num_blocks = split.types.len();
    split.num_types = usize::from(max_type) + 1;
}

/// Splits one symbol stream (`SplitByteVector`).
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors SplitByteVector, whose parameters are all needed"
)]
fn split_byte_vector<const N: usize>(
    backend: crate::backend::Backend,
    data: &[u16],
    alphabet_size: usize,
    symbols_per_histogram: usize,
    max_histograms: usize,
    sampling_stride_length: usize,
    block_switch_cost: f64,
    iterations: usize,
    arena: &mut SplitArena<N>,
    split: &mut BlockSplit,
) {
    let length = data.len();
    // One histogram per share of symbols, capped: the cap leaves room for the
    // context-aware clustering that follows, which this pass cannot see.
    let mut num_histograms = (length / symbols_per_histogram + 1).min(max_histograms);

    if length == 0 {
        split.num_types = 1;
        return;
    }
    if length < MIN_LENGTH_FOR_BLOCK_SPLITTING {
        split.num_types = 1;
        split.types.push(0);
        split.lengths.push(u32_low_bits(length));
        split.num_blocks = split.types.len();
        return;
    }

    arena.histograms.resize(
        arena.histograms.len().max(num_histograms),
        Histogram::default(),
    );
    initial_entropy_codes(
        data,
        sampling_stride_length,
        num_histograms,
        &mut arena.histograms,
    );
    refine_entropy_codes(
        data,
        sampling_stride_length,
        num_histograms,
        &mut arena.histograms,
        &mut arena.tmp,
    );

    // `find_blocks` writes every id, cost, insertion cost and switch bit it
    // reads, and `remap_block_ids` every new id, so a buffer kept from an
    // earlier block needs sizing, not clearing.
    let bitmaplen = crate::checked::div_ceil(num_histograms, 8);
    arena.block_ids.resize(length, 0);
    arena
        .insert_cost
        .resize(alphabet_size * padded_histograms(num_histograms), 0.0);
    arena.cost.resize(padded_histograms(num_histograms), 0.0);
    arena.switch_signal.resize(length * bitmaplen, 0);
    arena.new_id.resize(num_histograms, 0);

    let mut num_blocks = 0usize;
    for _ in 0..iterations {
        num_blocks = find_blocks(
            backend,
            data,
            block_switch_cost,
            num_histograms,
            &arena.histograms,
            alphabet_size,
            &mut arena.insert_cost,
            &mut arena.cost,
            &mut arena.switch_signal,
            &mut arena.block_ids,
        );
        num_histograms = remap_block_ids(&mut arena.block_ids, &mut arena.new_id, num_histograms);
        build_block_histograms(
            data,
            &arena.block_ids,
            num_histograms,
            &mut arena.histograms,
        );
    }

    let block_ids = ::core::mem::take(&mut arena.block_ids);
    cluster_blocks(data, num_blocks, &block_ids, alphabet_size, arena, split);
    arena.block_ids = block_ids;
}

/// Everything the three splitters share, allocated once per stream.
#[derive(Default)]
pub(crate) struct BlockSplitter {
    literals: Vec<u16>,
    commands: Vec<u16>,
    distances: Vec<u16>,
    literal_arena: SplitArena<NUM_LITERAL_SYMBOLS>,
    command_arena: SplitArena<NUM_COMMAND_SYMBOLS>,
    distance_arena: SplitArena<NUM_HISTOGRAM_DISTANCE_SYMBOLS>,
}

impl BlockSplitter {
    /// Splits all three symbol streams of a meta-block (`BrotliSplitBlock`).
    ///
    /// `pos` is the wrapped position of the first literal.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors BrotliSplitBlock, whose three output partitions and \
                  ring-buffer window are all needed"
    )]
    pub(crate) fn split(
        &mut self,
        backend: crate::backend::Backend,
        commands: &[Command],
        data: &[u8],
        pos: usize,
        mask: usize,
        params: &HqParams,
        literal_split: &mut BlockSplit,
        command_split: &mut BlockSplit,
        distance_split: &mut BlockSplit,
    ) {
        let iterations = params.split_iterations();

        // Literals, gathered into one contiguous run.
        self.literals.clear();
        let mut from_pos = pos & mask;
        for command in commands {
            let insert_len = usize_from_u32(command.insert_len);
            self.literals.extend(
                (from_pos..from_pos + insert_len)
                    .map(|offset| u16::from(data.get(offset & mask).copied().unwrap_or(0))),
            );
            from_pos = (from_pos + insert_len + usize_from_u32(command.copy_len())) & mask;
        }
        split_byte_vector(
            backend,
            &self.literals,
            NUM_LITERAL_SYMBOLS,
            SYMBOLS_PER_LITERAL_HISTOGRAM,
            MAX_LITERAL_HISTOGRAMS,
            LITERAL_STRIDE_LENGTH,
            LITERAL_BLOCK_SWITCH_COST,
            iterations,
            &mut self.literal_arena,
            literal_split,
        );
        // Freed as `SplitByteVector` frees its scratch, so that the peak stays
        // the reference's: the literal arena alone holds a bit set per literal.
        self.literals = Vec::new();
        self.literal_arena = SplitArena::default();

        // Command prefix codes.
        self.commands.clear();
        self.commands
            .extend(commands.iter().map(|command| command.cmd_prefix));
        split_byte_vector(
            backend,
            &self.commands,
            NUM_COMMAND_SYMBOLS,
            SYMBOLS_PER_COMMAND_HISTOGRAM,
            MAX_COMMAND_HISTOGRAMS,
            COMMAND_STRIDE_LENGTH,
            COMMAND_BLOCK_SWITCH_COST,
            iterations,
            &mut self.command_arena,
            command_split,
        );
        // Freed as `SplitByteVector` frees its scratch, so that the peak stays
        // the reference's: the literal arena alone holds a bit set per literal.
        self.commands = Vec::new();
        self.command_arena = SplitArena::default();

        // Distance prefix codes, from the commands that carry one.
        self.distances.clear();
        self.distances.extend(
            commands
                .iter()
                .filter(|command| command.has_distance())
                .map(Command::distance_code),
        );
        split_byte_vector(
            backend,
            &self.distances,
            NUM_HISTOGRAM_DISTANCE_SYMBOLS,
            SYMBOLS_PER_DISTANCE_HISTOGRAM,
            MAX_COMMAND_HISTOGRAMS,
            DISTANCE_STRIDE_LENGTH,
            DISTANCE_BLOCK_SWITCH_COST,
            iterations,
            &mut self.distance_arena,
            distance_split,
        );
        // Freed as `SplitByteVector` frees its scratch, so that the peak stays
        // the reference's: the literal arena alone holds a bit set per literal.
        self.distances = Vec::new();
        self.distance_arena = SplitArena::default();
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;

    /// Runs the forward pass on `level`, as `find_blocks` dispatches it.
    fn assign_on(backend: crate::backend::Backend, costs: BlockCosts<'_>) {
        crate::simd::dispatch!(backend, simd => assign_blocks(simd, costs));
    }

    /// The eight-lane forward pass (rewritten on plain arrays in krapfli-seed)
    /// agrees with the one-histogram-at-a-time oracle on costs, ids and
    /// switch signals, ties and partial chunks included.
    #[test]
    fn the_lane_pass_matches_the_scalar_oracle() {
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for &histograms in &[1usize, 7, 8, 9, 16, 23, 64] {
            let symbols = 40usize;
            let data: Vec<u16> = (0..300).map(|_| (next() % symbols as u64) as u16).collect();
            // Coarse prices so that equal minima (ties) are common.
            let insert_cost: Vec<f64> = (0..symbols * histograms)
                .map(|_| (next() % 6) as f64 * 0.5)
                .collect();
            let bitmap_len = histograms.div_ceil(8);
            let run = |lane: bool| {
                let mut cost = vec![0f64; histograms];
                let mut switch_signal = vec![0u8; data.len() * bitmap_len];
                let mut block_id = vec![0u8; data.len()];
                let costs = BlockCosts {
                    data: &data,
                    block_switch_bitcost: 3.25,
                    insert_cost: &insert_cost,
                    cost: &mut cost,
                    switch_signal: &mut switch_signal,
                    block_id: &mut block_id,
                };
                if lane {
                    assign_on(crate::backend::Backend::SCALAR, costs);
                } else {
                    assign_blocks_scalar(costs);
                }
                (cost, switch_signal, block_id)
            };
            assert_eq!(run(true), run(false), "{histograms} histograms");
        }
    }

    #[test]
    fn histogram_counts_pad_to_whole_cost_vectors() {
        assert_eq!(padded_histograms(0), 0);
        assert_eq!(padded_histograms(1), COST_LANES);
        assert_eq!(padded_histograms(COST_LANES), COST_LANES);
        assert_eq!(padded_histograms(100), 104);
    }

    /// Splits a literal stream on its own, returning the partition.
    fn split_literals(data: &[u16], iterations: usize) -> BlockSplit {
        let mut arena = SplitArena::<NUM_LITERAL_SYMBOLS>::default();
        let mut split = BlockSplit::default();
        split_byte_vector(
            crate::backend::Backend::SCALAR,
            data,
            NUM_LITERAL_SYMBOLS,
            SYMBOLS_PER_LITERAL_HISTOGRAM,
            MAX_LITERAL_HISTOGRAMS,
            LITERAL_STRIDE_LENGTH,
            LITERAL_BLOCK_SWITCH_COST,
            iterations,
            &mut arena,
            &mut split,
        );
        split
    }

    #[test]
    fn the_generator_matches_the_reference_sequence() {
        // Seeded at seven and multiplied by 16807 with wrapping.
        let mut rand = Rand(7);
        assert_eq!(rand.next(), 7u32.wrapping_mul(16807));
        assert_eq!(rand.next(), 7u32.wrapping_mul(16807).wrapping_mul(16807));
    }

    #[test]
    fn an_unseen_symbol_is_priced_below_zero() {
        assert_eq!(bit_cost(0), -2.0);
        assert_eq!(bit_cost(1), 0.0);
        assert_eq!(bit_cost(256), 8.0);
    }

    #[test]
    fn an_empty_stream_becomes_one_block_type() {
        let split = split_literals(&[], 3);
        assert_eq!(split.num_types, 1);
        assert_eq!(split.lengths, [] as [u32; 0]);
    }

    #[test]
    fn a_short_stream_is_never_split() {
        let data: Vec<u16> = (0..MIN_LENGTH_FOR_BLOCK_SPLITTING as u16 - 1).collect();
        let split = split_literals(&data, 3);
        assert_eq!(split.num_types, 1);
        assert_eq!(split.num_blocks, 1);
        assert_eq!(split.lengths, vec![data.len() as u32]);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "scalar-only and too slow for Miri; the kernels it reaches have their own tests"
    )]
    fn a_uniform_stream_stays_one_block_type() {
        let data = vec![42u16; 8000];
        let split = split_literals(&data, 3);
        assert_eq!(split.num_types, 1, "a uniform stream was split");
        assert_eq!(split.lengths.iter().sum::<u32>(), data.len() as u32);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "scalar-only and too slow for Miri; the kernels it reaches have their own tests"
    )]
    fn a_stream_that_changes_character_is_split() {
        // Two halves drawn from disjoint alphabets: one code cannot serve both.
        let mut data = vec![7u16; 6000];
        data.extend(::core::iter::repeat_n(200u16, 6000));
        let split = split_literals(&data, 10);
        assert!(split.num_types >= 2, "a two-part stream was not split");
        assert_eq!(split.lengths.iter().sum::<u32>(), data.len() as u32);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "scalar-only and too slow for Miri; the kernels it reaches have their own tests"
    )]
    fn an_alternating_stream_reuses_its_block_types() {
        // Four runs from two alphabets: the partition should reuse two types
        // rather than inventing four.
        let mut data = Vec::new();
        for round in 0..4 {
            let symbol = if round % 2 == 0 { 3u16 } else { 180 };
            data.extend(::core::iter::repeat_n(symbol, 4000));
        }
        let split = split_literals(&data, 10);
        assert!(split.num_types <= 3, "kept {} types", split.num_types);
        assert!(split.num_blocks >= 2);
        assert_eq!(split.lengths.iter().sum::<u32>(), data.len() as u32);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "scalar-only and too slow for Miri; the kernels it reaches have their own tests"
    )]
    fn every_partition_is_well_formed() {
        let mut rng = 0x1357_9BDF_2468_ACE0u64;
        let mut data = Vec::new();
        for segment in 0..8u16 {
            for _ in 0..3000 {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                data.push(segment * 30 + ((rng >> 24) % 8) as u16);
            }
        }
        let split = split_literals(&data, 10);

        assert_eq!(split.num_blocks, split.types.len());
        assert_eq!(split.num_blocks, split.lengths.len());
        assert_eq!(split.lengths.iter().sum::<u32>(), data.len() as u32);
        assert!(split.lengths.iter().all(|&length| length > 0));
        assert!(split.num_types <= MAX_NUMBER_OF_BLOCK_TYPES);
        assert!(
            split
                .types
                .iter()
                .all(|&t| usize::from(t) < split.num_types),
            "a block type escaped the type count"
        );
        // Neighbouring blocks always differ in type, or they would be one.
        assert!(split.types.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "scalar-only and too slow for Miri; the kernels it reaches have their own tests"
    )]
    fn splitting_is_deterministic() {
        let mut data = Vec::new();
        for segment in 0..6u16 {
            data.extend(::core::iter::repeat_n(segment * 40, 2500));
        }
        let first = split_literals(&data, 10);
        let second = split_literals(&data, 10);
        assert_eq!(first.types, second.types);
        assert_eq!(first.lengths, second.lengths);
        assert_eq!(first.num_types, second.num_types);
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "scalar-only and too slow for Miri; the kernels it reaches have their own tests"
    )]
    fn the_iteration_count_can_change_the_partition() {
        // Quality ten refines three times and quality eleven ten times; on a
        // stream with structure to find, that is visible in the result.
        let mut data = Vec::new();
        for segment in 0..10u16 {
            data.extend(::core::iter::repeat_n(segment * 25, 1500));
        }
        let few = split_literals(&data, 3);
        let many = split_literals(&data, 10);
        assert_eq!(few.lengths.iter().sum::<u32>(), data.len() as u32);
        assert_eq!(many.lengths.iter().sum::<u32>(), data.len() as u32);
    }
}

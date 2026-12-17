// SPDX-License-Identifier: MIT
//! Building a meta-block the high-quality way.
//!
//! Ports `BrotliBuildMetaBlock`, `ComputeDistanceCost` and
//! `RecomputeDistancePrefixes` from `c/enc/metablock.c`, together with
//! `BrotliBuildHistogramsWithContext` from `c/enc/histogram.c`, of the pinned
//! reference (`google/brotli` v1.2.0, commit `028fb5a`).
//!
//! Three things happen here that the greedy builder does not do. The distance
//! alphabet is re-chosen for this block by pricing every legal combination of
//! postfix and direct codes. The literal histograms are gathered per block type
//! *and* per context, sixty-four of them per type, rather than through a fixed
//! static map. And all of those histograms are then clustered down to what the
//! format allows, which is what produces the context map the decoder reads.

use alloc::vec::Vec;

use super::block_splitter::BlockSplitter;
use super::cast::usize_from_u32;
use super::cluster::{ClusterArena, ClusterLimits, cluster_histograms};
use super::params::HqParams;
use crate::ix;
use crate::shared::bit_cost::population_cost;
use crate::shared::block_split::BlockSplit;
use crate::shared::command::{Command, prefix_encode_copy_distance};
use crate::shared::constants::NUM_LITERAL_SYMBOLS;
use crate::shared::distance::{DistanceParams, MAX_NPOSTFIX, NUM_HISTOGRAM_DISTANCE_SYMBOLS};
use crate::shared::format::ContextMode;
use crate::shared::histogram::{HistogramCommand, HistogramDistance, HistogramLiteral};
use crate::shared::metablock::{DISTANCE_CONTEXT_BITS, LITERAL_CONTEXT_BITS, MetaBlockSplit};

/// Most histograms a meta-block may end up with, one per block-type byte.
const MAX_NUMBER_OF_HISTOGRAMS: usize = 256;

/// Walks a block split symbol by symbol, reporting the current type.
///
/// Mirrors `BlockSplitIterator`.
struct BlockSplitIterator<'a> {
    split: &'a BlockSplit,
    idx: usize,
    type_: usize,
    length: u32,
}

impl<'a> BlockSplitIterator<'a> {
    /// Starts at the first block of `split`.
    fn new(split: &'a BlockSplit) -> Self {
        Self {
            split,
            idx: 0,
            type_: 0,
            length: split.lengths.first().copied().unwrap_or(0),
        }
    }

    /// Advances one symbol, returning the block type it belongs to.
    fn next(&mut self) -> usize {
        if self.length == 0 && self.idx.saturating_add(1) < self.split.num_blocks {
            self.idx = self.idx.saturating_add(1);
            self.type_ = usize::from(ix::at(&self.split.types, self.idx));
            self.length = ix::at(&self.split.lengths, self.idx);
        }
        self.length = self.length.saturating_sub(1);
        self.type_
    }
}

/// Rewrites the distance prefixes of `commands` under new parameters.
///
/// Mirrors `RecomputeDistancePrefixes`, which runs once the block has settled
/// on an alphabet different from the one the commands were created with.
fn recompute_distance_prefixes(
    commands: &mut [Command],
    original: &DistanceParams,
    new: &DistanceParams,
) {
    if original.postfix_bits == new.postfix_bits && original.num_direct == new.num_direct {
        return;
    }
    for command in commands.iter_mut().filter(|command| command.has_distance()) {
        let distance = usize_from_u32(command.restore_distance_code(original));
        let (prefix, extra) =
            prefix_encode_copy_distance(distance, new.num_direct, new.postfix_bits);
        command.dist_prefix = prefix;
        command.dist_extra = extra;
    }
}

/// Prices coding `commands`' distances under `new`.
///
/// Mirrors `ComputeDistanceCost`. Returns `None` when a distance cannot be
/// expressed at all under the candidate alphabet, which rules it out.
fn compute_distance_cost(
    commands: &[Command],
    original: &DistanceParams,
    new: &DistanceParams,
    tmp: &mut HistogramDistance,
) -> Option<f64> {
    tmp.clear();
    let equal_params =
        original.postfix_bits == new.postfix_bits && original.num_direct == new.num_direct;
    let mut extra_bits = 0f64;

    for command in commands.iter().filter(|command| command.has_distance()) {
        let dist_prefix = if equal_params {
            command.dist_prefix
        } else {
            let distance = command.restore_distance_code(original);
            if distance > new.max_distance {
                return None;
            }
            prefix_encode_copy_distance(usize_from_u32(distance), new.num_direct, new.postfix_bits)
                .0
        };
        tmp.add(usize::from(dist_prefix & 0x3FF));
        extra_bits += f64::from(dist_prefix >> 10);
    }
    // Priced over the whole histogram alphabet, not the candidate's own
    // limit: `BrotliPopulationCostDistance` always uses
    // `BROTLI_NUM_HISTOGRAM_DISTANCE_SYMBOLS`, and narrowing it here would make
    // a wide alphabet look cheaper than the reference thinks it is.
    Some(population_cost(tmp, NUM_HISTOGRAM_DISTANCE_SYMBOLS) + extra_bits)
}

/// Chooses the distance alphabet this meta-block will use.
///
/// Mirrors the parameter search at the top of `BrotliBuildMetaBlock`: it walks
/// postfix bits outward and, for each, direct-code counts upward, stopping a
/// row as soon as the cost turns. The awkward `ndirect_msb` carry between rows
/// is the reference's, and it decides which combinations are examined at all.
fn choose_distance_params(
    commands: &[Command],
    large_window: bool,
    original: DistanceParams,
    tmp: &mut HistogramDistance,
) -> DistanceParams {
    let mut best = original;
    let mut best_dist_cost = 1e99f64;
    let mut check_orig = true;
    let mut ndirect_msb = 0u32;

    for npostfix in 0..=MAX_NPOSTFIX {
        while ndirect_msb < 16 {
            let ndirect = ndirect_msb << npostfix;
            let candidate = DistanceParams::for_window(large_window, npostfix, ndirect);
            if npostfix == original.postfix_bits && ndirect == original.num_direct {
                check_orig = false;
            }
            let Some(dist_cost) = compute_distance_cost(commands, &original, &candidate, tmp)
            else {
                break;
            };
            if dist_cost > best_dist_cost {
                break;
            }
            best_dist_cost = dist_cost;
            best = candidate;
            ndirect_msb = ndirect_msb.saturating_add(1);
        }
        ndirect_msb = ndirect_msb.saturating_sub(1);
        ndirect_msb /= 2;
    }

    if check_orig
        && let Some(dist_cost) = compute_distance_cost(commands, &original, &original, tmp)
        && dist_cost < best_dist_cost
    {
        best = original;
    }
    best
}

/// The ring-buffer window and surroundings one meta-block is built from.
#[derive(Clone, Copy)]
pub(crate) struct MetaBlockInput<'a> {
    /// The SIMD backend the splitter runs on.
    pub(crate) backend: crate::backend::Backend,
    /// The encoder's resolved parameters.
    pub(crate) params: &'a HqParams,
    /// The ring buffer holding the meta-block's bytes.
    pub(crate) data: &'a [u8],
    /// Wrapped position of the meta-block's first byte.
    pub(crate) pos: usize,
    /// Ring-buffer mask: every position is read as `data[position & mask]`.
    pub(crate) mask: usize,
    /// The byte before the meta-block.
    pub(crate) prev_byte: u8,
    /// The byte before [`MetaBlockInput::prev_byte`].
    pub(crate) prev_byte2: u8,
    /// How literal contexts are derived from the two previous bytes.
    pub(crate) context_mode: ContextMode,
}

impl MetaBlockInput<'_> {
    /// The byte at ring position `position`, or zero past the buffer.
    #[inline]
    fn byte_at(&self, position: usize) -> u8 {
        ix::at(self.data, position & self.mask)
    }
}

/// The three partitions of a meta-block's symbol streams.
#[derive(Clone, Copy)]
struct Splits<'a> {
    literal: &'a BlockSplit,
    command: &'a BlockSplit,
    distance: &'a BlockSplit,
}

/// The per-context histograms [`build_histograms_with_context`] fills in.
struct ContextHistograms<'a> {
    literal: &'a mut [HistogramLiteral],
    command: &'a mut [HistogramCommand],
    distance: &'a mut [HistogramDistance],
}

/// Gathers the per-context histograms of a meta-block.
///
/// Mirrors `BrotliBuildHistogramsWithContext`. A literal's histogram is chosen
/// by its block type and, unless context modelling is off, by the two bytes
/// before it; a distance's by its block type and the command's distance
/// context.
fn build_histograms_with_context(
    commands: &[Command],
    splits: Splits<'_>,
    input: &MetaBlockInput<'_>,
    context_mode: Option<ContextMode>,
    histograms: &mut ContextHistograms<'_>,
) {
    // Positions are only ever read through the ring-buffer mask, so they
    // advance in the reference's modular `size_t` arithmetic.
    let mut pos = input.pos;
    let mut prev_byte = input.prev_byte;
    let mut prev_byte2 = input.prev_byte2;
    let mut literal_it = BlockSplitIterator::new(splits.literal);
    let mut command_it = BlockSplitIterator::new(splits.command);
    let mut distance_it = BlockSplitIterator::new(splits.distance);

    for command in commands {
        let block_type = command_it.next();
        if let Some(histogram) = histograms.command.get_mut(block_type) {
            histogram.add(usize::from(command.cmd_prefix));
        }
        for _ in 0..command.insert_len {
            let block_type = literal_it.next();
            let context = match context_mode {
                Some(mode) => (block_type << LITERAL_CONTEXT_BITS)
                    .saturating_add(mode.context(prev_byte, prev_byte2)),
                None => block_type,
            };
            let literal = input.byte_at(pos);
            if let Some(histogram) = histograms.literal.get_mut(context) {
                histogram.add(usize::from(literal));
            }
            prev_byte2 = prev_byte;
            prev_byte = literal;
            pos = pos.wrapping_add(1);
        }
        pos = pos.wrapping_add(usize_from_u32(command.copy_len()));
        if command.copy_len() == 0 {
            continue;
        }
        prev_byte2 = input.byte_at(pos.wrapping_sub(2));
        prev_byte = input.byte_at(pos.wrapping_sub(1));
        if command.cmd_prefix >= 128 {
            let block_type = distance_it.next();
            let context =
                (block_type << DISTANCE_CONTEXT_BITS).saturating_add(command.distance_context());
            if let Some(histogram) = histograms.distance.get_mut(context) {
                histogram.add(usize::from(command.distance_code()));
            }
        }
    }
}

/// Everything the high-quality meta-block builder reuses across blocks.
#[derive(Default)]
pub(crate) struct MetaBlockBuilder {
    splitter: BlockSplitter,
    distance_tmp: HistogramDistance,
    literal_histograms: Vec<HistogramLiteral>,
    distance_histograms: Vec<HistogramDistance>,
    literal_cluster: ClusterArena<NUM_LITERAL_SYMBOLS>,
    distance_cluster: ClusterArena<NUM_HISTOGRAM_DISTANCE_SYMBOLS>,
}

impl MetaBlockBuilder {
    /// Builds one meta-block, re-tuning `dist` for it (`BrotliBuildMetaBlock`).
    ///
    /// `commands` is rewritten in place when the distance alphabet changes, and
    /// `dist` is updated to what the block will actually be written with.
    pub(crate) fn build(
        &mut self,
        input: &MetaBlockInput<'_>,
        commands: &mut [Command],
        dist: &mut DistanceParams,
        mb: &mut MetaBlockSplit,
    ) {
        let params = input.params;
        let original = *dist;
        *dist = choose_distance_params(
            commands,
            params.window.is_large(),
            original,
            &mut self.distance_tmp,
        );
        recompute_distance_prefixes(commands, &original, dist);

        self.splitter.split(input, commands, mb);

        // With context modelling on, every block type owns sixty-four literal
        // histograms; with it off, one.
        let context_mode = (!params.disable_literal_context_modeling).then_some(input.context_mode);
        let literal_context_multiplier = if context_mode.is_some() {
            1usize << LITERAL_CONTEXT_BITS
        } else {
            1
        };

        let literal_histograms_size = mb
            .literal_split
            .num_types
            .saturating_mul(literal_context_multiplier);
        self.literal_histograms.clear();
        self.literal_histograms
            .resize(literal_histograms_size, HistogramLiteral::default());

        let distance_histograms_size = mb.distance_split.num_types << DISTANCE_CONTEXT_BITS;
        self.distance_histograms.clear();
        self.distance_histograms
            .resize(distance_histograms_size, HistogramDistance::default());

        mb.command_histograms.clear();
        mb.command_histograms
            .resize(mb.command_split.num_types, HistogramCommand::default());

        build_histograms_with_context(
            commands,
            Splits {
                literal: &mb.literal_split,
                command: &mb.command_split,
                distance: &mb.distance_split,
            },
            input,
            context_mode,
            &mut ContextHistograms {
                literal: &mut self.literal_histograms,
                command: &mut mb.command_histograms,
                distance: &mut self.distance_histograms,
            },
        );

        self.cluster_literals(params.disable_literal_context_modeling, mb);
        self.cluster_distances(mb);
    }

    /// Clusters the literal context histograms into `mb`, then spreads the
    /// result over every context when modelling is off. Clustering rebuilds
    /// the map from scratch.
    fn cluster_literals(&mut self, context_modeling_disabled: bool, mb: &mut MetaBlockSplit) {
        cluster_histograms(
            &self.literal_histograms,
            ClusterLimits {
                data_size: NUM_LITERAL_SYMBOLS,
                max_histograms: MAX_NUMBER_OF_HISTOGRAMS,
            },
            &mut self.literal_cluster,
            &mut mb.literal_histograms,
            &mut mb.literal_context_map,
        );
        // The per-context histograms are freed once clustered, as in
        // `BrotliBuildMetaBlock`; keeping them would double the largest
        // allocation of the build while the meta-block is written.
        self.literal_histograms = Vec::new();
        self.literal_cluster = ClusterArena::default();
        if context_modeling_disabled {
            spread_context_map(&mut mb.literal_context_map, mb.literal_split.num_types);
        }
    }

    /// Clusters the distance context histograms into `mb`.
    fn cluster_distances(&mut self, mb: &mut MetaBlockSplit) {
        cluster_histograms(
            &self.distance_histograms,
            ClusterLimits {
                data_size: NUM_HISTOGRAM_DISTANCE_SYMBOLS,
                max_histograms: MAX_NUMBER_OF_HISTOGRAMS,
            },
            &mut self.distance_cluster,
            &mut mb.distance_histograms,
            &mut mb.distance_context_map,
        );
        self.distance_histograms = Vec::new();
        self.distance_cluster = ClusterArena::default();
    }
}

/// Widens a map with one entry per block type to one entry per literal
/// context of each block type, every context taking its block type's entry.
fn spread_context_map(context_map: &mut Vec<u32>, num_types: usize) {
    const CONTEXTS: usize = 1 << LITERAL_CONTEXT_BITS;
    context_map.resize(num_types << LITERAL_CONTEXT_BITS, 0);
    // Back to front, so each block type's entry is read before the contexts
    // of an earlier block type overwrite it.
    for block_type in (0..num_types).rev() {
        let assigned = ix::at(context_map, block_type);
        ix::sub_mut(
            context_map,
            block_type << LITERAL_CONTEXT_BITS
                ..(block_type << LITERAL_CONTEXT_BITS).saturating_add(CONTEXTS),
        )
        .fill(assigned);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds commands that copy from a spread of distances.
    fn commands(count: usize, dist: &DistanceParams) -> Vec<Command> {
        (0..count)
            .map(|index| Command::new(dist, 6, 10 + index % 40, 0, 20 + (index * 7) % 4000))
            .collect()
    }

    #[test]
    fn the_split_iterator_walks_every_block_in_turn() {
        let split = BlockSplit {
            num_types: 3,
            num_blocks: 3,
            types: vec![0, 2, 1],
            lengths: vec![2, 3, 1],
        };
        let mut it = BlockSplitIterator::new(&split);
        let seen: Vec<usize> = (0..6).map(|_| it.next()).collect();
        assert_eq!(seen, vec![0, 0, 2, 2, 2, 1]);
    }

    #[test]
    fn an_empty_split_reports_type_zero() {
        let split = BlockSplit::default();
        let mut it = BlockSplitIterator::new(&split);
        assert_eq!(it.next(), 0);
        assert_eq!(it.next(), 0);
    }

    #[test]
    fn recomputing_prefixes_is_a_no_op_under_the_same_parameters() {
        let dist = DistanceParams::default();
        let mut cmds = commands(50, &dist);
        let before = cmds.clone();
        recompute_distance_prefixes(&mut cmds, &dist, &dist);
        assert_eq!(cmds, before);
    }

    #[test]
    fn recomputing_prefixes_preserves_the_distance() {
        let original = DistanceParams::default();
        let new = DistanceParams::new(2, 8);
        let mut cmds = commands(200, &original);
        let distances: Vec<u32> = cmds
            .iter()
            .filter(|c| c.has_distance())
            .map(|c| c.restore_distance_code(&original))
            .collect();

        recompute_distance_prefixes(&mut cmds, &original, &new);

        let after: Vec<u32> = cmds
            .iter()
            .filter(|c| c.has_distance())
            .map(|c| c.restore_distance_code(&new))
            .collect();
        assert_eq!(distances, after);
    }

    #[test]
    fn an_unrepresentable_distance_rules_a_candidate_out() {
        // More postfix bits *widen* the alphabet, so the narrowest candidate is
        // the plain one; a distance past its ceiling is what no candidate can
        // express. RFC 7932 window sizes never produce such a distance, so this
        // guard is unreachable in practice — but it is the reference's, and
        // getting it wrong would silently accept an invalid alphabet.
        let wide = DistanceParams::new(3, 120);
        let narrow = DistanceParams::default();
        assert!(narrow.max_distance < wide.max_distance);

        let mut tmp = HistogramDistance::default();
        let far = vec![Command::new(
            &wide,
            0,
            10,
            0,
            narrow.max_distance as usize + 1,
        )];
        assert!(compute_distance_cost(&far, &wide, &narrow, &mut tmp).is_none());
        // The same command under an alphabet that can hold it prices fine.
        assert!(compute_distance_cost(&far, &wide, &wide, &mut tmp).is_some());
    }

    #[test]
    fn the_chosen_alphabet_can_express_every_distance() {
        let original = DistanceParams::default();
        let mut tmp = HistogramDistance::default();
        let cmds = commands(500, &original);
        let chosen = choose_distance_params(&cmds, false, original, &mut tmp);
        for command in &cmds {
            if command.has_distance() {
                assert!(command.restore_distance_code(&original) <= chosen.max_distance);
            }
        }
        assert!(chosen.postfix_bits <= MAX_NPOSTFIX);
    }

    #[test]
    fn the_chosen_alphabet_never_costs_more_than_the_original() {
        let original = DistanceParams::default();
        let mut tmp = HistogramDistance::default();
        for cmds in [
            // One distance repeated: direct codes make its extra bits vanish.
            (0..300)
                .map(|_| Command::new(&original, 4, 12, 0, 20))
                .collect::<Vec<_>>(),
            // A spread of distances: the plain alphabet is hard to beat.
            commands(500, &original),
        ] {
            let chosen = choose_distance_params(&cmds, false, original, &mut tmp);
            let before = compute_distance_cost(&cmds, &original, &original, &mut tmp)
                .expect("the original alphabet always prices");
            let after = compute_distance_cost(&cmds, &original, &chosen, &mut tmp)
                .expect("the chosen alphabet always prices");
            assert!(
                after <= before,
                "chose a dearer alphabet: {after} vs {before}"
            );
        }
    }

    #[test]
    fn a_repeated_distance_earns_direct_codes() {
        // Every command at the same distance: a direct code spends no extra
        // bits on it at all, which is exactly what the search is looking for.
        let original = DistanceParams::default();
        let mut tmp = HistogramDistance::default();
        let cmds: Vec<Command> = (0..300)
            .map(|_| Command::new(&original, 4, 12, 0, 20))
            .collect();
        let chosen = choose_distance_params(&cmds, false, original, &mut tmp);
        assert!(chosen.num_direct > 0, "no direct codes were chosen");
    }
}

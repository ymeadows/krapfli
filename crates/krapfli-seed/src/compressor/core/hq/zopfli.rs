// SPDX-License-Identifier: MIT
//! The dynamic program that chooses qualities ten and eleven's commands.
//!
//! Ports `c/enc/backward_references_hq.c` from the pinned reference
//! (`google/brotli` v1.2.0, commit `028fb5a`).
//!
//! The greedy encoder decides one command at a time and never reconsiders. This
//! one prices every command that could start at every position and then takes
//! the cheapest path through the whole block. Three things make that tractable:
//! only the eight cheapest command starts are ever expanded, a copy shorter
//! than one already known to reach a position is skipped outright, and a very
//! long copy lets the search stride past the positions it covers.
//!
//! Every comparison below is a strict `<` on an `f32`, so the arithmetic in
//! [`super::cost`] is as much a part of the output as the decisions here are.

use alloc::vec::Vec;

use crate::simd::Simd;

use super::super::cache_probe::{ProbeSite, derived_distances};
use super::cast::{
    f32_from_u32, i32_from_u32_bits, i32_low_bits, u8_low_bits, u32_low_bits, usize_from_i32_bits,
    usize_from_u32,
};
use super::cost::ZopfliCostModel;
use super::h10::{BackwardMatch, BinaryTreeMatcher, HASH_TYPE_LENGTH, STORE_LOOKAHEAD};
use super::literal_cost::RingSpan;
use super::nodes::{INFINITY, PosData, StartPosQueue, ZopfliNode};
use super::params::HqParams;
use crate::compressor::core::rfc9841::context::SharedContextInner;
use crate::ix::{at, set, sub, tail};
use crate::shared::command::{
    Command, copy_length_code, insert_length_code, prefix_encode_copy_distance,
};
use crate::shared::distance::NUM_DISTANCE_SHORT_CODES;
use crate::shared::format::{COPY_EXTRA, INS_EXTRA};
use crate::shared::match_len::find_match_length;

/// Copy length past which the search strides rather than examining every byte
/// (`BROTLI_LONG_COPY_QUICK_STEP`).
const LONG_COPY_QUICK_STEP: usize = 16_384;

/// One short distance code's probe of the distance cache.
#[derive(Copy, Clone)]
struct CacheProbe {
    /// Which of the four cached distances the code reads.
    slot: u8,
    /// What it adds to that distance.
    offset: i8,
}

impl CacheProbe {
    /// Returns the distance this probe reads from `cache`.
    #[expect(
        clippy::inline_always,
        reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
    )]
    #[inline(always)]
    fn distance(self, cache: &[i32; 4]) -> usize {
        // The slot is always below four; the mask only spares a range check.
        let base = at(cache, usize::from(self.slot) & 3);
        // A sum past `i32::MAX` wraps negative, which the callers' range test
        // rejects like any other invalid distance.
        usize_from_i32_bits(base.wrapping_add(i32::from(self.offset)))
    }
}

/// How each of the sixteen short distance codes reads the distance cache
/// (`kDistanceCacheIndex` and `kDistanceCacheOffset`, kept together so the
/// loop over them loads one byte pair per code).
///
/// The first four codes are the cached distances themselves, the next six are
/// the freshest one nudged by up to three either way, and the last six do the
/// same to the second freshest.
const CACHE_PROBES: [CacheProbe; usize_from_u32(NUM_DISTANCE_SHORT_CODES)] = [
    CacheProbe { slot: 0, offset: 0 },
    CacheProbe { slot: 1, offset: 0 },
    CacheProbe { slot: 2, offset: 0 },
    CacheProbe { slot: 3, offset: 0 },
    CacheProbe {
        slot: 0,
        offset: -1,
    },
    CacheProbe { slot: 0, offset: 1 },
    CacheProbe {
        slot: 0,
        offset: -2,
    },
    CacheProbe { slot: 0, offset: 2 },
    CacheProbe {
        slot: 0,
        offset: -3,
    },
    CacheProbe { slot: 0, offset: 3 },
    CacheProbe {
        slot: 1,
        offset: -1,
    },
    CacheProbe { slot: 1, offset: 1 },
    CacheProbe {
        slot: 1,
        offset: -2,
    },
    CacheProbe { slot: 1, offset: 2 },
    CacheProbe {
        slot: 1,
        offset: -3,
    },
    CacheProbe { slot: 1, offset: 3 },
];

/// Hits [`ProbeMemo`] holds: one per short code for each of eight starts.
const MEMO_HITS: usize = 8 * usize_from_u32(NUM_DISTANCE_SHORT_CODES);

/// Probe results of the distance caches already tried at one position.
///
/// Queued start positions reached through literals carry identical distance
/// caches; their probe sequences (codes hit, lengths found) are identical too,
/// only the prices differ, so a repeated cache replays the recorded hits.
/// Slot `k` holds start `k`'s cache, and its hits are
/// `hits[ends[k - 1]..ends[k]]`. A start finds at most one hit per short
/// code, so eight starts never fill `hits`; quality 11 queues five.
pub(crate) struct ProbeMemo {
    /// The distance cache each start probed; zeros never match a real one.
    caches: [[i32; 4]; 8],
    /// Where each start's hits end in `hits`.
    ends: [u8; 8],
    /// Short code, longest length before the hit, and length found.
    hits: [(u8, u32, u32); MEMO_HITS],
}

impl ProbeMemo {
    /// Appends a hit to `slot`'s record: code `code` extended a copy of
    /// `best_len` bytes to `len`.
    #[inline]
    fn record(&mut self, slot: usize, code: usize, best_len: usize, len: usize) {
        let end = usize::from(at(&self.ends, slot));
        if let Some(hit) = self.hits.get_mut(end) {
            // Exact: code is below 16 and both lengths came from u32 values.
            *hit = (u8_low_bits(code), u32_low_bits(best_len), u32_low_bits(len));
            if let Some(end) = self.ends.get_mut(slot) {
                *end = end.saturating_add(1);
            }
        }
    }

    /// Where the hits of slot `k` start: the end of slot `k - 1`, or zero.
    ///
    /// For `k == 0` the index wraps past the end and reads as zero.
    #[inline]
    fn start_of(&self, k: usize) -> usize {
        usize::from(at(&self.ends, k.wrapping_sub(1)))
    }
}

impl Default for ProbeMemo {
    fn default() -> Self {
        Self {
            caches: [[0; 4]; 8],
            ends: [0; 8],
            hits: [(0, 0, 0); MEMO_HITS],
        }
    }
}

/// The mutable encoder state a Zopfli pass consumes and updates.
pub(crate) struct ZopfliState {
    /// The four distances that have short codes.
    pub(crate) dist_cache: [i32; 4],
    /// Literals produced but not yet attached to a command.
    pub(crate) last_insert_len: usize,
    /// Literals in the commands emitted for the current meta-block.
    pub(crate) num_literals: usize,
}

impl Default for ZopfliState {
    /// Returns the state a fresh stream starts from.
    fn default() -> Self {
        Self {
            dist_cache: [4, 11, 15, 16],
            last_insert_len: 0,
            num_literals: 0,
        }
    }
}

/// Reusable storage for one stream's worth of Zopfli passes.
///
/// Allocated once and grown only when a larger block arrives, so no position
/// and no dynamic-programming edge ever allocates.
pub(crate) struct ZopfliWorkspace {
    nodes: Vec<ZopfliNode>,
    queue: StartPosQueue,
    /// Matches at the position being examined, for quality ten.
    scratch: Vec<BackwardMatch>,
    /// Every position's matches end to end, for quality eleven.
    arena: Vec<BackwardMatch>,
    /// How many of [`ZopfliWorkspace::arena`] belong to each position.
    num_matches: Vec<u32>,
    model: ZopfliCostModel,
}

impl ZopfliWorkspace {
    /// Creates a workspace whose buffers are sized per block by `prepare`.
    pub(crate) fn new(alphabet_size: usize) -> Self {
        Self {
            nodes: Vec::new(),
            queue: StartPosQueue::default(),
            scratch: Vec::new(),
            arena: Vec::new(),
            num_matches: Vec::new(),
            model: ZopfliCostModel::new(alphabet_size),
        }
    }

    /// Sizes every buffer for a block of `num_bytes` and clears the nodes.
    fn prepare(&mut self, num_bytes: usize, alphabet_size: usize) {
        self.nodes.clear();
        self.nodes
            .resize(num_bytes.saturating_add(1), ZopfliNode::default());
        self.queue.clear();
        self.scratch.clear();
        self.model.reserve(num_bytes, alphabet_size);
    }

    /// Resets the nodes and prices the block for one quality-eleven pass:
    /// from the literal costs alone, or from the `previous` pass's commands.
    fn start_pass(
        &mut self,
        span: RingSpan<'_>,
        previous: Option<&[Command]>,
        last_insert_len: usize,
    ) {
        self.reset_nodes(span.len);
        match previous {
            None => self
                .model
                .set_from_literal_costs(span.pos, span.data, span.mask, span.len),
            Some(commands) => self
                .model
                .set_from_commands(span, commands, last_insert_len),
        }
    }

    /// Resets the nodes to the stub without touching anything else.
    fn reset_nodes(&mut self, num_bytes: usize) {
        self.nodes.clear();
        self.nodes
            .resize(num_bytes.saturating_add(1), ZopfliNode::default());
    }
}

/// Returns the shortest copy that could still improve a later position.
///
/// Mirrors `ComputeMinimumCopyLength`. Anything shorter reaches a position that
/// is already cheaper to arrive at than the best case here, so it can be skipped
/// without pricing it. The cost floor rises by a bit at each copy-length code
/// bucket, because a longer copy needs an extra length bit.
#[inline]
fn compute_minimum_copy_length(
    start_cost: f32,
    nodes: &[ZopfliNode],
    num_bytes: usize,
    pos: usize,
) -> usize {
    let mut min_cost = start_cost;
    let mut len = 2usize;
    let mut next_len_bucket = 4usize;
    let mut next_len_offset = 10usize;
    loop {
        let index = pos.saturating_add(len);
        let reachable =
            index <= num_bytes && nodes.get(index).is_some_and(|node| node.cost() <= min_cost);
        if !reachable {
            break;
        }
        len = len.saturating_add(1);
        if len == next_len_offset {
            min_cost += 1.0;
            next_len_offset = next_len_offset.saturating_add(next_len_bucket);
            next_len_bucket = next_len_bucket.saturating_mul(2);
        }
    }
    len
}

/// Returns the position whose command supplies the next cached distance.
///
/// Mirrors `ComputeDistanceShortcut`. A command that does not update the
/// distance cache (a dictionary reference, or one coded with the last
/// distance) is transparent: the shortcut points straight past it to whatever
/// did.
fn compute_distance_shortcut(
    block_start: usize,
    pos: usize,
    max_backward_limit: usize,
    gap: usize,
    nodes: &[ZopfliNode],
) -> u32 {
    let Some(node) = nodes.get(pos) else {
        return 0;
    };
    let c_len = usize_from_u32(node.copy_length());
    let i_len = usize_from_u32(node.insert_length());
    let dist = usize_from_u32(node.copy_distance());
    if pos == 0 {
        0
    } else if dist.saturating_add(c_len) <= block_start.saturating_add(pos).saturating_add(gap)
        && dist <= max_backward_limit.saturating_add(gap)
        && node.distance_code() > 0
    {
        u32_low_bits(pos)
    } else {
        // The command that arrives here starts `c_len + i_len` bytes back.
        let start = pos.saturating_sub(c_len).saturating_sub(i_len);
        nodes.get(start).map_or(0, ZopfliNode::shortcut)
    }
}

/// Fills `dist_cache` with the four distances in effect at `pos`.
///
/// Mirrors `ComputeDistanceCache`, walking the shortcut chain backwards until
/// it has four distances or runs out of block, then falling back on the cache
/// the block started with.
fn compute_distance_cache(
    pos: usize,
    starting_dist_cache: &[i32; 4],
    nodes: &[ZopfliNode],
    dist_cache: &mut [i32; 4],
) {
    let mut filled = 0usize;
    let mut p = nodes
        .get(pos)
        .map_or(0, |node| usize_from_u32(node.shortcut()));
    for slot in dist_cache.iter_mut() {
        if p == 0 {
            break;
        }
        let Some(node) = nodes.get(p) else {
            break;
        };
        let i_len = usize_from_u32(node.insert_length());
        let c_len = usize_from_u32(node.copy_length());
        *slot = i32_from_u32_bits(node.copy_distance());
        filled = filled.saturating_add(1);
        // The shortcut invariant guarantees `p >= c_len + i_len >= 2`.
        let start = p.saturating_sub(c_len).saturating_sub(i_len);
        p = nodes
            .get(start)
            .map_or(0, |node| usize_from_u32(node.shortcut()));
    }
    // The fallback reads the saved cache from *its* beginning, not from the
    // slot being filled: whatever the chain could not supply is taken in order
    // from the distances the block started with. Indexing both sides in
    // parallel would put the wrong distance behind every short code.
    for (slot, &distance) in dist_cache.iter_mut().skip(filled).zip(starting_dist_cache) {
        *slot = distance;
    }
}

/// Records `pos`'s distance shortcut and queues it if it is worth starting from.
///
/// Mirrors `EvaluateNode`. Reading the cost has to happen first: computing the
/// shortcut overwrites it, since the two share a word.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors EvaluateNode, whose parameters are all needed"
)]
fn evaluate_node(
    block_start: usize,
    pos: usize,
    max_backward_limit: usize,
    gap: usize,
    starting_dist_cache: &[i32; 4],
    model: &ZopfliCostModel,
    queue: &mut StartPosQueue,
    nodes: &mut [ZopfliNode],
) {
    let Some(node_cost) = nodes.get(pos).map(ZopfliNode::cost) else {
        return;
    };
    let shortcut = compute_distance_shortcut(block_start, pos, max_backward_limit, gap, nodes);
    if let Some(node) = nodes.get_mut(pos) {
        node.set_shortcut(shortcut);
    }
    // Only a position cheaper than spelling everything out as literals is worth
    // starting a command from.
    if node_cost <= model.literal_costs(0, pos) {
        let mut posdata = PosData {
            pos,
            distance_cache: [0; 4],
            cost: node_cost,
            costdiff: node_cost - model.literal_costs(0, pos),
        };
        compute_distance_cache(pos, starting_dist_cache, nodes, &mut posdata.distance_cache);
        queue.push(posdata);
    }
}

/// The cost model, the start queue and the nodes one pass works on.
struct DpState<'a> {
    model: &'a ZopfliCostModel,
    queue: &'a mut StartPosQueue,
    nodes: &'a mut [ZopfliNode],
}

/// Everything `update_nodes` needs that does not change between positions.
struct UpdateContext<'a> {
    num_bytes: usize,
    block_start: usize,
    ringbuffer: &'a [u8],
    ringbuffer_mask: usize,
    params: &'a HqParams,
    max_backward_limit: usize,
    starting_dist_cache: &'a [i32; 4],
    /// Total attached prefix bytes; the reference's `gap`, zero without one.
    gap: usize,
}

/// What one position's cache probes need, fixed for the whole position.
struct CacheSearch<'a> {
    site: ProbeSite<'a>,
    /// The addressable ring, as in `site`.
    window: &'a [u8],
    ringbuffer: &'a [u8],
    mask: usize,
    cur_ix: usize,
    cur_ix_masked: usize,
    max_distance: usize,
    /// Bytes left in the block from this position.
    max_len: usize,
    /// The shortest copy that could still improve a later position.
    min_len: usize,
}

impl CacheSearch<'_> {
    /// Returns the first code in `pending` whose distance reaches a copy
    /// longer than `best_len`, with that distance and the copy's length.
    ///
    /// `continuation` is the byte at `best_len` such a copy has to agree on.
    #[expect(
        clippy::inline_always,
        reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
    )]
    #[inline(always)]
    fn first_longer<S: Simd>(
        &self,
        simd: S,
        mut pending: u32,
        cache: &[i32; 4],
        (best_len, continuation): (usize, u8),
    ) -> Option<(usize, usize, usize)> {
        while pending != 0 {
            let code = usize_from_u32(pending.trailing_zeros());
            // Clears the lowest set bit; `pending` is not zero.
            pending &= pending.wrapping_sub(1);
            let Some(probe) = CACHE_PROBES.get(code) else {
                continue;
            };
            let backward = probe.distance(cache);
            // One unsigned compare admits exactly `1..=max_distance`: a zero
            // distance wraps below it and a negative one wraps above, and every
            // ordinary window distance is also within the dictionary bound the
            // reference tests first.
            if backward.wrapping_sub(1) >= self.max_distance {
                continue;
            }
            // An ordinary backward reference into the window, measured only
            // when it can beat `best_len`. The candidate set may hold codes
            // this rejects. `backward` is at most `cur_ix`.
            let prev_ix = self.cur_ix.wrapping_sub(backward) & self.mask;
            if self.window.get(prev_ix.saturating_add(best_len)) != Some(&continuation) {
                continue;
            }
            let len = find_match_length(
                simd,
                self.ringbuffer,
                prev_ix,
                self.cur_ix_masked,
                self.max_len,
            );
            // The continuation byte is only a filter: earlier bytes can
            // disagree, leaving no newly reachable copy length.
            if len > best_len {
                return Some((code, backward, len));
            }
        }
        None
    }
}

/// The prices of commands from one start position to the copies after `pos`.
struct Pricing<'m, 'n> {
    model: &'m ZopfliCostModel,
    nodes: &'n mut [ZopfliNode],
    /// Copy-code prices for short blocks; see [`ZopfliCostModel::command_costs`].
    scratch: [f32; 32],
    pos: usize,
    /// The start position commands are priced from.
    start: usize,
    inscode: u16,
    /// Cost of reaching `pos` from `start` before the copy is priced.
    base_cost: f32,
    /// The longest copy recorded so far.
    result: usize,
}

impl Pricing<'_, '_> {
    /// Prices commands from `start`, whose cost difference is `start_costdiff`.
    #[inline]
    fn begin(&mut self, start: usize, start_costdiff: f32) {
        self.start = start;
        self.inscode = insert_length_code(self.pos.saturating_sub(start));
        self.base_cost = start_costdiff
            + f32_from_u32(at(&INS_EXTRA, usize::from(self.inscode)))
            + self.model.literal_costs(0, self.pos);
    }

    /// Prices every length from `best_len + 1` to `len` of the copy short code
    /// `code` makes at `backward`.
    #[expect(
        clippy::inline_always,
        reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
    )]
    #[inline(always)]
    fn price_cache_copy(&mut self, code: usize, backward: usize, (best_len, len): (usize, usize)) {
        let Self {
            model,
            nodes,
            scratch,
            pos,
            start,
            inscode,
            base_cost,
            result,
        } = self;
        let (pos, start, inscode, base_cost) = (*pos, *start, *inscode, *base_cost);
        let dist_cost = base_cost + model.distance_cost(code);
        let command_costs = model.command_costs(inscode, code == 0, scratch);
        // The node array extends one past the block, so the range is always
        // inside it; an empty one prices nothing.
        let first = pos.saturating_add(best_len).saturating_add(1);
        let reached = nodes
            .get_mut(first..=pos.saturating_add(len))
            .unwrap_or_default();
        let cheap_insert = code == 0 && inscode < 8;
        let short_code = code.saturating_add(1);
        let mut longest = *result;
        for (l, node) in (best_len.saturating_add(1)..).zip(reached) {
            let copycode = copy_length_code(l);
            let cost = if cheap_insert && copycode < 16 {
                base_cost
            } else {
                dist_cost
            } + f32_from_u32(at(&COPY_EXTRA, usize::from(copycode)))
                + at(command_costs, usize::from(copycode) & 31);
            if cost < node.cost() {
                node.record(pos, start, l, l, backward, short_code, cost);
                longest = longest.max(l);
            }
        }
        *result = longest;
    }

    /// Replays the probe hits of an earlier start at this position whose
    /// distance cache equals `cache`, returning whether there was one.
    ///
    /// Otherwise opens slot `k` of `memo` for this start's own hits.
    #[expect(
        clippy::inline_always,
        reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
    )]
    #[inline(always)]
    fn replay(&mut self, memo: &mut ProbeMemo, k: usize, cache: &[i32; 4]) -> bool {
        let previous = (0..k).find(|&j| memo.caches.get(j) == Some(cache));
        let Some(j) = previous else {
            set(&mut memo.caches, k, *cache);
            let start = memo.start_of(k);
            set(&mut memo.ends, k, u8_low_bits(start));
            return false;
        };
        let to = usize::from(at(&memo.ends, j));
        for &(code, best_len, len) in sub(&memo.hits, memo.start_of(j)..to) {
            let code = usize::from(code);
            let Some(probe) = CACHE_PROBES.get(code) else {
                continue;
            };
            let lens = (usize_from_u32(best_len), usize_from_u32(len));
            self.price_cache_copy(code, probe.distance(cache), lens);
        }
        set(&mut memo.caches, k, [0, 0, 0, 0]);
        let start = memo.start_of(k);
        set(&mut memo.ends, k, u8_low_bits(start));
        true
    }

    /// Prices the matches the tree found, from the current start.
    #[expect(
        clippy::inline_always,
        reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
    )]
    #[inline(always)]
    fn price_matches(&mut self, matches: &[BackwardMatch], min_len: usize, limits: &MatchLimits) {
        let mut len = min_len;
        for &m in matches {
            len = self.price_match(m, len, limits);
        }
    }

    /// Prices the lengths from `len` up to `m`'s own, returning the first
    /// length the next match has to price from.
    #[expect(
        clippy::inline_always,
        reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
    )]
    #[inline(always)]
    fn price_match(&mut self, m: BackwardMatch, len: usize, limits: &MatchLimits) -> usize {
        let model = self.model;
        let dist = usize_from_u32(m.distance);
        let is_dictionary_match = dist > limits.dictionary_limit;
        // Every cached distance has been tried already, so these are always
        // written with a full distance code.
        let dist_code = dist
            .saturating_add(usize_from_u32(NUM_DISTANCE_SHORT_CODES))
            .saturating_sub(1);
        let (dist_symbol, _) =
            prefix_encode_copy_distance(dist_code, limits.num_direct, limits.postfix_bits);
        let distnumextra = u32::from(dist_symbol >> 10);
        let dist_cost = self.base_cost
            + f32_from_u32(distnumextra)
            + model.distance_cost(usize::from(dist_symbol & 0x3FF));

        // Try every copy length up to this match's. A dictionary word has
        // only one meaningful length, and a very long copy is not worth
        // examining shorter prefixes of.
        let max_match_len = m.length();
        let mut len = len;
        if len < max_match_len && (is_dictionary_match || max_match_len > limits.max_zopfli_len) {
            len = max_match_len;
        }
        if len > max_match_len {
            return len;
        }
        let (pos, start) = (self.pos, self.start);
        let command_costs = model.command_costs(self.inscode, false, &mut self.scratch);
        let reached = self
            .nodes
            .get_mut(pos.saturating_add(len)..=pos.saturating_add(max_match_len))
            .unwrap_or_default();
        let mut longest = self.result;
        for (l, node) in (len..).zip(reached) {
            let len_code = if is_dictionary_match {
                m.length_code()
            } else {
                l
            };
            let copycode = copy_length_code(len_code);
            let cost = dist_cost
                + f32_from_u32(at(&COPY_EXTRA, usize::from(copycode)))
                + at(command_costs, usize::from(copycode) & 31);
            if cost < node.cost() {
                node.record(pos, start, l, len_code, dist, 0, cost);
                longest = longest.max(l);
            }
        }
        self.result = longest;
        max_match_len.saturating_add(1)
    }
}

/// What pricing the tree's matches needs beyond the start position.
struct MatchLimits {
    /// A distance past this is a dictionary reference.
    dictionary_limit: usize,
    max_zopfli_len: usize,
    num_direct: u32,
    postfix_bits: u32,
}

/// Prices the copies reachable through `cache`, the distance cache of the
/// current start, recording each hit in `memo` when one is given.
#[expect(
    clippy::inline_always,
    reason = "measured as a set with the other pricing helpers: plain #[inline] made quality 11 6% to 14% slower"
)]
#[inline(always)]
fn probe_cache<S: Simd, const ENABLE_PREFIX: bool, const INDEPENDENT: bool>(
    search: &CacheSearch<'_>,
    simd: S,
    cache: &[i32; 4],
    mut memo: Option<(&mut ProbeMemo, usize)>,
    pricing: &mut Pricing<'_, '_>,
) {
    // An independent fragment carries no distance cache.
    if INDEPENDENT {
        return;
    }
    let mut best_len = search.min_len.saturating_sub(1);
    // Codes below `next_code` have been tried at the current `best_len`; each
    // time a copy extends it, the rest are filtered again against the new
    // continuation byte, as the reference's sequential loop does.
    let mut next_code = 0u32;
    let distances = derived_distances(simd, cache);
    while best_len < search.max_len {
        // The byte a longer copy would have to agree on; a copy that would run
        // off the ring ends the search.
        let Some(&continuation) = search
            .window
            .get(search.cur_ix_masked.saturating_add(best_len))
        else {
            break;
        };
        let found =
            search
                .site
                .candidates::<S, true>(simd, distances, cache, best_len, continuation);
        // With an attached prefix, a distance outside the window is the
        // prefix arm's to decide, whatever its byte.
        let admitted = if ENABLE_PREFIX {
            found.agree & found.valid | !found.valid
        } else {
            found.agree & found.valid
        };
        let pending = u32::from(admitted) & (u32::MAX << next_code);
        let Some((code, backward, len)) =
            search.first_longer(simd, pending, cache, (best_len, continuation))
        else {
            break;
        };
        if let Some((memo, slot)) = memo.as_mut() {
            memo.record(*slot, code, best_len, len);
        }
        pricing.price_cache_copy(code, backward, (best_len, len));
        best_len = len;
        next_code = u32_low_bits(code).saturating_add(1);
    }
}

/// Prices every command that could start at `pos`, returning the longest copy.
///
/// Mirrors `UpdateNodes`. The two halves are the reference's: first the copies
/// reachable through the distance cache, from each of the queued start
/// positions in turn, then the matches the tree found, but only from the two
/// cheapest starts, because a further start with the same distances rarely
/// pays.
///
/// With `MEMO` (quality 11, which queues several starts) a start whose
/// distance cache equals an earlier start's at this position replays that
/// start's probe hits from `memo` instead of probing again: the probes read
/// only the cache and the input, so they find the same copies, and only the
/// prices, which depend on the start, are recomputed, in the same order.
/// Quality 10 queues one start and builds without it.
fn update_nodes<S: Simd, const ENABLE_PREFIX: bool, const INDEPENDENT: bool, const MEMO: bool>(
    simd: S,
    ctx: &UpdateContext<'_>,
    pos: usize,
    matches: &[BackwardMatch],
    dp: &mut DpState<'_>,
) -> usize {
    let cur_ix = ctx.block_start.saturating_add(pos);
    let max_distance = cur_ix.min(ctx.max_backward_limit);
    // Without an attached prefix the gap is a compile-time zero.
    let gap = if ENABLE_PREFIX { ctx.gap } else { 0 };
    let dictionary_start = cur_ix.min(ctx.max_backward_limit);
    // The addressable ring: a probe past its mask is the reference's
    // out-of-window test, and a shorter buffer is never probed past
    // what it holds.
    let window = ctx
        .ringbuffer
        .get(..=ctx.ringbuffer_mask)
        .unwrap_or(ctx.ringbuffer);
    let max_iters = ctx.params.max_zopfli_candidates();

    evaluate_node(
        ctx.block_start,
        pos,
        ctx.max_backward_limit,
        gap,
        ctx.starting_dist_cache,
        dp.model,
        dp.queue,
        dp.nodes,
    );

    let min_len = {
        let posdata = dp.queue.at(0);
        let min_cost =
            posdata.cost + dp.model.min_cost_cmd() + dp.model.literal_costs(posdata.pos, pos);
        compute_minimum_copy_length(min_cost, dp.nodes, ctx.num_bytes, pos)
    };
    let search = CacheSearch {
        site: ProbeSite {
            window,
            cur_ix,
            mask: ctx.ringbuffer_mask,
            max_distance,
        },
        window,
        ringbuffer: ctx.ringbuffer,
        mask: ctx.ringbuffer_mask,
        cur_ix,
        cur_ix_masked: cur_ix & ctx.ringbuffer_mask,
        max_distance,
        max_len: ctx.num_bytes.saturating_sub(pos),
        min_len,
    };
    let limits = MatchLimits {
        dictionary_limit: dictionary_start.saturating_add(gap),
        max_zopfli_len: ctx.params.max_zopfli_len(),
        num_direct: ctx.params.dist.num_direct,
        postfix_bits: ctx.params.dist.postfix_bits,
    };
    let queue = &mut *dp.queue;
    let mut pricing = Pricing {
        model: dp.model,
        nodes: &mut *dp.nodes,
        scratch: [INFINITY; 32],
        pos,
        start: 0,
        inscode: 0,
        base_cost: 0.0,
        result: 0,
    };
    let memoize = MEMO && !INDEPENDENT && max_iters > 1;

    // Command starts in order of increasing cost difference.
    for k in 0..max_iters.min(queue.len()) {
        let posdata = *queue.at(k);
        let cache = posdata.distance_cache;
        pricing.begin(posdata.pos, posdata.costdiff);

        // A cache already probed at this position: replay its hits.
        let replayed = memoize && pricing.replay(&mut queue.memo, k, &cache);
        if !replayed {
            // Copies reachable through this start position's distance cache.
            let memo = memoize.then_some((&mut queue.memo, k));
            probe_cache::<S, ENABLE_PREFIX, INDEPENDENT>(&search, simd, &cache, memo, &mut pricing);
        }

        // Beyond the second start position only new cached distances help, and
        // those have just been tried.
        if k >= 2 {
            continue;
        }
        pricing.price_matches(matches, min_len, &limits);
    }
    pricing.result
}

/// Turns the finished node array into a forward chain of commands.
///
/// Mirrors `ComputeShortestPathFromNodes`: walk back from the end along the
/// command that reached each node, writing into each node the length of the
/// command that follows it.
fn compute_shortest_path_from_nodes(num_bytes: usize, nodes: &mut [ZopfliNode]) -> usize {
    let mut index = num_bytes;
    let mut num_commands = 0usize;
    // Trailing literals are not a command; back up over them. Node zero has
    // length zero, so the walk stops there.
    while nodes
        .get(index)
        .is_some_and(|node| node.insert_length() == 0 && node.length == 1)
    {
        let Some(previous) = index.checked_sub(1) else {
            break;
        };
        index = previous;
    }
    if let Some(node) = nodes.get_mut(index) {
        node.set_next(u32::MAX);
    }
    while index != 0 {
        // A missing node ends the walk at the start.
        let len = nodes
            .get(index)
            .map_or(index, |node| usize_from_u32(node.command_length()));
        if len == 0 {
            break;
        }
        index = index.saturating_sub(len);
        if let Some(node) = nodes.get_mut(index) {
            node.set_next(u32_low_bits(len));
        }
        num_commands = num_commands.saturating_add(1);
    }
    num_commands
}

/// The block a pass's commands are emitted for.
struct BlockRef<'a> {
    num_bytes: usize,
    block_start: usize,
    params: &'a HqParams,
    /// Total attached prefix bytes; zero without one.
    gap: usize,
}

/// Walks the chosen path forward, emitting commands.
///
/// Mirrors `BrotliZopfliCreateCommands`, including its distance-cache update:
/// a dictionary reference and a copy coded with the last distance both leave
/// the cache alone.
fn create_commands(
    block: &BlockRef<'_>,
    nodes: &[ZopfliNode],
    state: &mut ZopfliState,
    commands: &mut Vec<Command>,
) {
    let params = block.params;
    let max_backward_limit = params.max_backward_limit();
    let mut pos = 0usize;
    let mut offset = nodes.first().map_or(u32::MAX, ZopfliNode::next);
    let mut first = true;

    while offset != u32::MAX {
        let Some(next) = nodes.get(pos.saturating_add(usize_from_u32(offset))) else {
            break;
        };
        let copy_length = usize_from_u32(next.copy_length());
        let mut insert_length = usize_from_u32(next.insert_length());
        pos = pos.saturating_add(insert_length);
        offset = next.next();
        if first {
            insert_length = insert_length.saturating_add(state.last_insert_len);
            state.last_insert_len = 0;
            first = false;
        }

        let distance = usize_from_u32(next.copy_distance());
        let len_code = usize_from_u32(next.length_code());
        let dictionary_start = block
            .block_start
            .saturating_add(pos)
            .min(max_backward_limit);
        let is_dictionary = distance > dictionary_start.saturating_add(block.gap);
        let dist_code = usize_from_u32(next.distance_code());

        commands.push(Command::new(
            &params.dist,
            insert_length,
            copy_length,
            i32_low_bits(len_code).saturating_sub(i32_low_bits(copy_length)),
            dist_code,
        ));

        if !is_dictionary && dist_code > 0 {
            state.dist_cache[3] = state.dist_cache[2];
            state.dist_cache[2] = state.dist_cache[1];
            state.dist_cache[1] = state.dist_cache[0];
            state.dist_cache[0] = i32_low_bits(distance);
        }

        state.num_literals = state.num_literals.saturating_add(insert_length);
        pos = pos.saturating_add(copy_length);
    }
    state.last_insert_len = state
        .last_insert_len
        .saturating_add(block.num_bytes.saturating_sub(pos));
}

/// The first position past the block's last store (`store_end`): a store
/// needs [`STORE_LOOKAHEAD`] bytes of the block after it.
fn store_end(position: usize, num_bytes: usize) -> usize {
    match num_bytes.checked_sub(STORE_LOOKAHEAD) {
        Some(rest) => position.saturating_add(rest).saturating_add(1),
        None => position,
    }
}

/// What the tree search at each position of a block needs.
struct MatchSearch<'a> {
    ringbuffer: &'a [u8],
    ringbuffer_mask: usize,
    position: usize,
    num_bytes: usize,
    max_backward_limit: usize,
    gap: usize,
    /// The largest distance the stream's distance parameters can code.
    max_distance: usize,
    short_scan: usize,
    attached: Option<&'a SharedContextInner>,
}

impl MatchSearch<'_> {
    /// Appends the matches at block offset `i` to `out` (the search half of
    /// the reference's per-position loop).
    #[inline]
    fn find<S: Simd, const INDEPENDENT: bool>(
        &self,
        simd: S,
        matcher: &mut BinaryTreeMatcher,
        i: usize,
        out: &mut Vec<BackwardMatch>,
    ) {
        let pos = self.position.saturating_add(i);
        let max_distance = pos.min(self.max_backward_limit);
        let dictionary_start = pos.min(self.max_backward_limit);
        let dictionary_distance = if INDEPENDENT {
            usize::MAX
        } else {
            dictionary_start.saturating_add(self.gap)
        };
        matcher.find_all_matches(
            simd,
            self.ringbuffer,
            self.ringbuffer_mask,
            pos,
            self.num_bytes.saturating_sub(i),
            max_distance,
            dictionary_distance,
            self.max_distance,
            self.short_scan,
            out,
        );
        if let Some(context) = self.attached {
            match *context {}
        }
    }

    /// Stores the positions after the one at block offset `i` that a copy of
    /// `len` bytes covers, so later positions still see them.
    #[inline]
    fn store_covered<S: Simd>(
        &self,
        simd: S,
        matcher: &mut BinaryTreeMatcher,
        i: usize,
        len: usize,
    ) {
        let pos = self.position.saturating_add(i);
        let end = pos
            .saturating_add(len)
            .min(store_end(self.position, self.num_bytes));
        matcher.store_range(
            simd,
            self.ringbuffer,
            self.ringbuffer_mask,
            pos.saturating_add(1)..end,
        );
    }
}

/// Evaluates the positions after block offset `i` that a copy of `skip`
/// bytes covers, without expanding them, and returns the last offset reached.
///
/// `covered` sees each evaluated offset.
#[inline]
fn evaluate_covered(
    ctx: &UpdateContext<'_>,
    dp: &mut DpState<'_>,
    i: usize,
    skip: usize,
    mut covered: impl FnMut(usize),
) -> usize {
    let mut i = i;
    let mut remaining = skip.saturating_sub(1);
    while remaining != 0 {
        i = i.saturating_add(1);
        if i.saturating_add(HASH_TYPE_LENGTH) > ctx.num_bytes {
            break;
        }
        evaluate_node(
            ctx.block_start,
            i,
            ctx.max_backward_limit,
            ctx.gap,
            ctx.starting_dist_cache,
            dp.model,
            dp.queue,
            dp.nodes,
        );
        covered(i);
        remaining = remaining.saturating_sub(1);
    }
    i
}

/// Runs the dynamic program over precomputed matches (`ZopfliIterate`).
///
/// Quality eleven's inner loop: every position's matches are already in the
/// arena, so this only prices them.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors ZopfliIterate, whose parameters are all needed"
)]
fn zopfli_iterate<S: Simd, const ENABLE_PREFIX: bool, const INDEPENDENT: bool>(
    simd: S,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &HqParams,
    gap: usize,
    starting_dist_cache: &[i32; 4],
    model: &ZopfliCostModel,
    num_matches: &[u32],
    arena: &[BackwardMatch],
    queue: &mut StartPosQueue,
    nodes: &mut [ZopfliNode],
) -> usize {
    let ctx = UpdateContext {
        num_bytes,
        block_start: position,
        ringbuffer,
        ringbuffer_mask,
        params,
        max_backward_limit: params.max_backward_limit(),
        starting_dist_cache,
        gap,
    };
    let max_zopfli_len = params.max_zopfli_len();

    if let Some(first) = nodes.first_mut() {
        first.length = 0;
        first.set_cost(0.0);
    }
    queue.clear();
    let mut dp = DpState {
        model,
        queue,
        nodes,
    };

    let mut cur_match_pos = 0usize;
    let mut i = 0usize;
    while i.saturating_add(3) < num_bytes {
        let count = usize_from_u32(at(num_matches, i));
        let matches = sub(arena, cur_match_pos..cur_match_pos.saturating_add(count));
        let mut skip =
            update_nodes::<_, ENABLE_PREFIX, INDEPENDENT, true>(simd, &ctx, i, matches, &mut dp);
        if skip < LONG_COPY_QUICK_STEP {
            skip = 0;
        }
        cur_match_pos = cur_match_pos.saturating_add(count);
        if let [only] = matches
            && only.length() > max_zopfli_len
        {
            skip = skip.max(only.length());
        }
        // The positions a long copy covers are only evaluated, not expanded.
        i = evaluate_covered(&ctx, &mut dp, i, skip, |covered| {
            cur_match_pos = cur_match_pos.saturating_add(usize_from_u32(at(num_matches, covered)));
        });
        i = i.saturating_add(1);
    }
    compute_shortest_path_from_nodes(num_bytes, dp.nodes)
}

/// Quality ten's inner loop: one tree query per position, priced immediately
/// and then thrown away.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors BrotliZopfliComputeShortestPath, whose parameters are all needed"
)]
fn zopfli_compute_shortest_path<S: Simd, const ENABLE_PREFIX: bool, const INDEPENDENT: bool>(
    simd: S,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &HqParams,
    attached: Option<&SharedContextInner>,
    starting_dist_cache: &[i32; 4],
    matcher: &mut BinaryTreeMatcher,
    workspace: &mut ZopfliWorkspace,
) -> usize {
    let max_backward_limit = params.max_backward_limit();
    let max_zopfli_len = params.max_zopfli_len();
    // Without `ENABLE_PREFIX` the attachment is a compile-time `None`, so
    // every prefix test below folds away and `gap` is a constant zero.
    let attached = if ENABLE_PREFIX { attached } else { None };
    let gap = attached.map_or(0, SharedContextInner::total_size);
    let search = MatchSearch {
        ringbuffer,
        ringbuffer_mask,
        position,
        num_bytes,
        max_backward_limit,
        gap,
        max_distance: usize_from_u32(params.dist.max_distance),
        short_scan: params.short_scan(),
        attached,
    };

    let ZopfliWorkspace {
        nodes,
        queue,
        scratch,
        model,
        ..
    } = workspace;
    if let Some(first) = nodes.first_mut() {
        first.length = 0;
        first.set_cost(0.0);
    }
    model.set_from_literal_costs(position, ringbuffer, ringbuffer_mask, num_bytes);
    queue.clear();
    let mut dp = DpState {
        model,
        queue,
        nodes,
    };

    let ctx = UpdateContext {
        num_bytes,
        block_start: position,
        ringbuffer,
        ringbuffer_mask,
        params,
        max_backward_limit,
        starting_dist_cache,
        gap,
    };

    let mut i = 0usize;
    while i.saturating_add(HASH_TYPE_LENGTH - 1) < num_bytes {
        scratch.clear();
        search.find::<S, INDEPENDENT>(simd, matcher, i, scratch);
        // A copy longer than the cap makes every shorter candidate irrelevant.
        if let Some(&longest) = scratch.last()
            && longest.length() > max_zopfli_len
        {
            scratch.clear();
            scratch.push(longest);
        }

        let mut skip =
            update_nodes::<_, ENABLE_PREFIX, INDEPENDENT, false>(simd, &ctx, i, scratch, &mut dp);
        if skip < LONG_COPY_QUICK_STEP {
            skip = 0;
        }
        if let [only] = scratch.as_slice()
            && only.length() > max_zopfli_len
        {
            skip = skip.max(only.length());
        }
        if skip > 1 {
            // The tail of the copy still has to reach the tree, or later
            // positions would not see it.
            search.store_covered(simd, matcher, i, skip);
        }
        i = evaluate_covered(&ctx, &mut dp, i, skip, |_| {});
        i = i.saturating_add(1);
    }
    compute_shortest_path_from_nodes(num_bytes, dp.nodes)
}

/// Turns `num_bytes` of input at `position` into quality ten's commands.
///
/// Mirrors `BrotliCreateZopfliBackwardReferences`: one cost model, one pass.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors BrotliCreateZopfliBackwardReferences, whose parameters are all needed"
)]
pub(crate) fn create_zopfli_backward_references<
    S: Simd,
    const ENABLE_PREFIX: bool,
    const INDEPENDENT: bool,
>(
    simd: S,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &HqParams,
    attached: Option<&SharedContextInner>,
    matcher: &mut BinaryTreeMatcher,
    workspace: &mut ZopfliWorkspace,
    state: &mut ZopfliState,
    commands: &mut Vec<Command>,
) {
    workspace.prepare(num_bytes, usize_from_u32(params.dist.alphabet_size_limit));
    let starting_dist_cache = state.dist_cache;
    // Without `ENABLE_PREFIX` the attachment is a compile-time `None`, so
    // every prefix test below folds away and `gap` is a constant zero.
    let attached = if ENABLE_PREFIX { attached } else { None };
    let gap = attached.map_or(0, SharedContextInner::total_size);
    zopfli_compute_shortest_path::<_, ENABLE_PREFIX, INDEPENDENT>(
        simd,
        num_bytes,
        position,
        ringbuffer,
        ringbuffer_mask,
        params,
        attached,
        &starting_dist_cache,
        matcher,
        workspace,
    );
    let block = BlockRef {
        num_bytes,
        block_start: position,
        params,
        gap,
    };
    create_commands(&block, &workspace.nodes, state, commands);
}

/// Finds every position's matches up front, for quality eleven.
///
/// A copy longer than the cap settles the positions it covers, so only it is
/// kept and those positions record no matches, which is what makes the arena
/// affordable.
fn collect_all_matches<S: Simd, const INDEPENDENT: bool>(
    simd: S,
    search: &MatchSearch<'_>,
    max_zopfli_len: usize,
    matcher: &mut BinaryTreeMatcher,
    workspace: &mut ZopfliWorkspace,
) {
    let num_bytes = search.num_bytes;
    let ZopfliWorkspace {
        arena, num_matches, ..
    } = workspace;
    arena.clear();
    // The reference starts its arena at four matches per byte and grows from
    // there; reserving the same up front keeps the peak comparable rather than
    // leaving it to `Vec`'s doubling from empty.
    crate::checked::reserve(arena, num_bytes.saturating_mul(4));
    // Filled in position order below, so it is never zeroed first.
    num_matches.clear();
    crate::checked::reserve(num_matches, num_bytes);

    let mut i = 0usize;
    while i.saturating_add(HASH_TYPE_LENGTH - 1) < num_bytes {
        let cur_match_pos = arena.len();
        search.find::<S, INDEPENDENT>(simd, matcher, i, arena);
        let found = arena.len().saturating_sub(cur_match_pos);
        num_matches.push(u32_low_bits(found));

        if found > 0
            && let Some(&longest) = arena.last()
            && longest.length() > max_zopfli_len
        {
            let match_len = longest.length();
            let skip = match_len.saturating_sub(1);
            arena.truncate(cur_match_pos);
            arena.push(longest);
            set(num_matches, i, 1);
            search.store_covered(simd, matcher, i, match_len);
            let stop = i.saturating_add(1).saturating_add(skip).min(num_bytes);
            num_matches.resize(stop, 0);
            i = i.saturating_add(skip);
        }
        i = i.saturating_add(1);
    }
    // The last positions are too short to hash and have no matches.
    num_matches.resize(num_bytes, 0);
}

/// Turns `num_bytes` of input at `position` into quality eleven's commands.
///
/// Mirrors `BrotliCreateHqZopfliBackwardReferences`. Two things separate it
/// from quality ten: every position's matches are found once up front, and the
/// whole dynamic program runs twice, the second time priced by the commands
/// the first produced, which is a far better model than the literal-cost
/// estimate it started from.
#[expect(
    clippy::too_many_arguments,
    reason = "mirrors BrotliCreateHqZopfliBackwardReferences, whose parameters are all needed"
)]
pub(crate) fn create_hq_zopfli_backward_references<
    S: Simd,
    const ENABLE_PREFIX: bool,
    const INDEPENDENT: bool,
>(
    simd: S,
    num_bytes: usize,
    position: usize,
    ringbuffer: &[u8],
    ringbuffer_mask: usize,
    params: &HqParams,
    attached: Option<&SharedContextInner>,
    matcher: &mut BinaryTreeMatcher,
    workspace: &mut ZopfliWorkspace,
    state: &mut ZopfliState,
    commands: &mut Vec<Command>,
) {
    let alphabet_size = usize_from_u32(params.dist.alphabet_size_limit);
    workspace.prepare(num_bytes, alphabet_size);
    // Without `ENABLE_PREFIX` the attachment is a compile-time `None`, so
    // every prefix test below folds away and `gap` is a constant zero.
    let attached = if ENABLE_PREFIX { attached } else { None };
    let gap = attached.map_or(0, SharedContextInner::total_size);
    let search = MatchSearch {
        ringbuffer,
        ringbuffer_mask,
        position,
        num_bytes,
        max_backward_limit: params.max_backward_limit(),
        gap,
        max_distance: usize_from_u32(params.dist.max_distance),
        short_scan: params.short_scan(),
        attached,
    };
    collect_all_matches::<S, INDEPENDENT>(
        simd,
        &search,
        params.max_zopfli_len(),
        matcher,
        workspace,
    );

    // The state the second pass has to start from again.
    let orig_num_literals = state.num_literals;
    let orig_last_insert_len = state.last_insert_len;
    let orig_dist_cache = state.dist_cache;
    let orig_num_commands = commands.len();
    let block = BlockRef {
        num_bytes,
        block_start: position,
        params,
        gap,
    };

    for iteration in 0..2 {
        let span = RingSpan {
            data: ringbuffer,
            pos: position,
            mask: ringbuffer_mask,
            len: num_bytes,
        };
        let previous = (iteration > 0).then(|| tail(commands, orig_num_commands));
        workspace.start_pass(span, previous, orig_last_insert_len);
        commands.truncate(orig_num_commands);
        state.num_literals = orig_num_literals;
        state.last_insert_len = orig_last_insert_len;
        state.dist_cache = orig_dist_cache;

        let ZopfliWorkspace {
            nodes,
            queue,
            arena,
            num_matches,
            model,
            ..
        } = workspace;
        zopfli_iterate::<_, ENABLE_PREFIX, INDEPENDENT>(
            simd,
            num_bytes,
            position,
            ringbuffer,
            ringbuffer_mask,
            params,
            gap,
            &orig_dist_cache,
            model,
            num_matches,
            arena,
            queue,
            nodes,
        );
        create_commands(&block, &workspace.nodes, state, commands);
    }
}

#[cfg(test)]
mod tests {}

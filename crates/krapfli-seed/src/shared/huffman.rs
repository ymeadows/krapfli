// SPDX-License-Identifier: MIT
//! Prefix-code construction and serialisation for the fast encoders.
//!
//! Ported from `c/enc/entropy_encode.c` and `c/enc/brotli_bit_stream.c` of the
//! pinned reference (`google/brotli` v1.2.0, commit `028fb5a`, MIT licence).
//! Tie-breaking, sort order and the RLE representation of code lengths are all
//! observable in the bitstream, so this module reproduces them exactly.

use alloc::vec::Vec;

use super::bits::{BitWriter, ByteBuffer};
use super::constants::{
    CODE_LENGTH_CODES, INITIAL_REPEATED_CODE_LENGTH, NUM_COMMAND_SYMBOLS,
    REPEAT_PREVIOUS_CODE_LENGTH, REPEAT_ZERO_CODE_LENGTH,
};
use super::tables::{
    CODE_LENGTH_HUFFMAN_DEPTHS, CODE_LENGTH_HUFFMAN_SYMBOLS, REVERSE_LUT, SHELL_GAPS, STORAGE_ORDER,
};
use crate::cast::{i32_to_usize, low_u8, u32_to_usize, usize_low_i16, usize_low_u16, usize_to_u64};
use crate::ix;

/// Number of nodes a Huffman build over `n` symbols needs.
pub(crate) const fn tree_capacity(symbols: usize) -> usize {
    symbols.saturating_mul(2).saturating_add(1)
}

/// Returns node scratch for a build over `leaves` used symbols.
///
/// The pool only ever grows: a build over more leaves than any earlier one
/// extends it, and everything else reuses what is there. Nothing is cleared,
/// because every build writes each node it reads. Sizing by the used symbols
/// rather than the alphabet keeps a cold encoder from zeroing the full
/// command-alphabet pool for a block that uses a few dozen symbols.
fn nodes_for(tree: &mut Vec<HuffmanNode>, leaves: usize) -> &mut [HuffmanNode] {
    let needed = tree_capacity(leaves);
    if tree.len() < needed {
        tree.resize(needed, HuffmanNode::default());
    }
    tree
}

/// One node of an in-construction Huffman tree.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct HuffmanNode {
    total_count: u32,
    index_left: i16,
    index_right_or_value: i16,
}

impl HuffmanNode {
    /// Node used to terminate the leaf and parent runs during merging.
    const SENTINEL: Self = Self {
        total_count: u32::MAX,
        index_left: -1,
        index_right_or_value: -1,
    };

    /// Creates a leaf holding `count` occurrences of symbol `value`.
    const fn leaf(count: u32, value: i16) -> Self {
        Self {
            total_count: count,
            index_left: -1,
            index_right_or_value: value,
        }
    }
}

impl Default for HuffmanNode {
    fn default() -> Self {
        Self::SENTINEL
    }
}

/// Assigns bit depths by walking the finished tree from node `root`.
///
/// Returns `false` when some symbol would need more than `max_depth` bits, in
/// which case the caller raises the fake minimum count and rebuilds.
fn set_depth(root: usize, pool: &[HuffmanNode], depth: &mut [u8], max_depth: i32) -> bool {
    let mut stack = [-1i32; 16];
    let mut level = 0i32;
    let mut p = root;
    loop {
        let node = ix::at(pool, p);
        if node.index_left >= 0 {
            level = level.saturating_add(1);
            if level > max_depth {
                return false;
            }
            if let Some(slot) = stack.get_mut(i32_to_usize(level)) {
                *slot = i32::from(node.index_right_or_value);
            }
            p = i32_to_usize(i32::from(node.index_left));
            continue;
        }
        if let Some(slot) = depth.get_mut(i32_to_usize(i32::from(node.index_right_or_value))) {
            // `level` is between 0 and `max_depth`, at most 15; keep its low byte.
            let [low, ..] = level.to_le_bytes();
            *slot = low;
        }
        // An entry past the stack counts as empty, so the walk always ends.
        while level >= 0
            && stack
                .get(i32_to_usize(level))
                .is_none_or(|&entry| entry == -1)
        {
            level = level.saturating_sub(1);
        }
        let Some(slot) = stack.get_mut(i32_to_usize(level)).filter(|_| level >= 0) else {
            return true;
        };
        p = i32_to_usize(*slot);
        *slot = -1;
    }
}

/// Orders the leaves least popular first.
///
/// With `TIE_BY_VALUE` the reference breaks ties by descending symbol index;
/// the fast literal builder compares counts only.
#[inline]
fn precedes<const TIE_BY_VALUE: bool>(v0: HuffmanNode, v1: HuffmanNode) -> bool {
    if TIE_BY_VALUE && v0.total_count == v1.total_count {
        return v0.index_right_or_value > v1.index_right_or_value;
    }
    v0.total_count < v1.total_count
}

/// Leaf counts below this are sorted by insertion rather than shell sort.
const INSERTION_SORT_LIMIT: usize = 13;

/// Input-size optimised shell sort (`SortHuffmanTreeItems`).
fn sort_items<const TIE_BY_VALUE: bool>(items: &mut [HuffmanNode], n: usize) {
    let items = ix::head_mut(items, n);
    if n < INSERTION_SORT_LIMIT {
        for i in 1..items.len() {
            insert_with_gap::<TIE_BY_VALUE>(items, i, 1);
        }
        return;
    }
    let first_gap = if n < 57 { 2 } else { 0 };
    for &gap in ix::tail(&SHELL_GAPS, first_gap) {
        for i in gap..items.len() {
            insert_with_gap::<TIE_BY_VALUE>(items, i, gap);
        }
    }
}

/// Moves `items[i]` back in steps of `gap` past every entry it precedes.
#[inline]
fn insert_with_gap<const TIE_BY_VALUE: bool>(items: &mut [HuffmanNode], i: usize, gap: usize) {
    let tmp = ix::at(items, i);
    let mut j = i;
    while let Some(back) = j.checked_sub(gap) {
        let entry = ix::at(items, back);
        if !precedes::<TIE_BY_VALUE>(tmp, entry) {
            break;
        }
        ix::set(items, j, entry);
        j = back;
    }
    ix::set(items, j, tmp);
}

/// Counts below this have a bucket of their own in `sort_leaves`.
///
/// 64 rather than 128 cut 0.4% more instructions from 1 KiB inputs at
/// quality 5 and 0.2% fewer from 128 KiB of `mapsdatazrh`.
const EXACT_COUNT_BUCKETS: usize = 64;

/// Buckets `sort_leaves` uses: the exact ones, then one per power of two up
/// to `u32::MAX`.
const COUNT_BUCKETS: usize =
    EXACT_COUNT_BUCKETS + 32 - u32_to_usize(EXACT_COUNT_BUCKETS.trailing_zeros());

/// Returns the bucket of a leaf with `count` occurrences.
const fn count_bucket(count: u32) -> usize {
    if u32_to_usize(count) < EXACT_COUNT_BUCKETS {
        u32_to_usize(count)
    } else {
        let log2 = match count.checked_ilog2() {
            Some(log2) => log2,
            None => 0,
        };
        EXACT_COUNT_BUCKETS.saturating_add(u32_to_usize(
            log2.saturating_sub(EXACT_COUNT_BUCKETS.trailing_zeros()),
        ))
    }
}

/// Writes a leaf for each used symbol of `data[..length]`, with counts raised
/// to `count_limit`, to the start of `tree`, least popular first, and returns
/// the nodes and the number of leaves.
///
/// The order is the one the reference's `SortHuffmanTreeItems` gives leaves
/// listed by descending symbol, and it is total: by count, then by
/// descending symbol. So a bucket sort reaches it as well. Leaves are
/// counted per bucket, each bucket's start found from the counts, and the
/// leaves placed by descending symbol, which orders a bucket holding one
/// count. Only the power-of-two buckets are sorted afterwards. One array
/// serves as start and cursor: once the leaves are placed, a bucket ends where
/// the next one starts. Too few leaves to fill the buckets' cost are sorted
/// by insertion, as the reference does.
fn sort_leaves<'a>(
    data: &[u32],
    length: usize,
    count_limit: u32,
    tree: &'a mut Vec<HuffmanNode>,
) -> (&'a mut [HuffmanNode], usize) {
    let data = ix::head(data, length);
    let mut rank = [0u16; COUNT_BUCKETS];
    super::scan::for_each_nonzero_u32(data, |_, count| {
        if let Some(size) = rank.get_mut(count_bucket(count.max(count_limit))) {
            *size = size.saturating_add(1);
        }
    });
    let n = rank
        .iter()
        .map(|&size| usize::from(size))
        .fold(0, usize::saturating_add);
    let tree = nodes_for(tree, n);

    if n < INSERTION_SORT_LIMIT {
        let mut k = 0usize;
        super::scan::for_each_nonzero_u32_rev(data, |i, count| {
            ix::set(
                tree,
                k,
                HuffmanNode::leaf(count.max(count_limit), usize_low_i16(i)),
            );
            k = k.saturating_add(1);
        });
        sort_items::<true>(tree, n);
        return (tree, n);
    }

    // At most 704 leaves, so the starts fit u16.
    let mut start = 0u16;
    for r in &mut rank {
        let size = *r;
        *r = start;
        start = start.saturating_add(size);
    }
    super::scan::for_each_nonzero_u32_rev(data, |i, count| {
        let count = count.max(count_limit);
        if let Some(slot) = rank.get_mut(count_bucket(count)) {
            ix::set(
                tree,
                usize::from(*slot),
                HuffmanNode::leaf(count, usize_low_i16(i)),
            );
            *slot = slot.saturating_add(1);
        }
    });
    // Each bucket ends where the next one starts.
    let bounds = rank.iter().zip(rank.iter().skip(1));
    for (&start, &end) in bounds.skip(EXACT_COUNT_BUCKETS - 1) {
        let (start, end) = (usize::from(start), usize::from(end));
        if end.saturating_sub(start) > 1 {
            sort_items::<true>(ix::sub_mut(tree, start..end), end.saturating_sub(start));
        }
    }
    (tree, n)
}

/// Merges the sorted leaves in `tree[..n]` into a complete Huffman tree.
///
/// Returns the index of the root node.
fn merge_nodes(tree: &mut [HuffmanNode], n: usize) -> usize {
    ix::set(tree, n, HuffmanNode::SENTINEL);
    ix::set(tree, n.saturating_add(1), HuffmanNode::SENTINEL);

    let mut i = 0usize;
    let mut j = n.saturating_add(1);
    for k in (1..n).rev() {
        let (left, left_count) = take_lighter(tree, &mut i, &mut j);
        let (right, right_count) = take_lighter(tree, &mut i, &mut j);
        let parent = n.saturating_mul(2).saturating_sub(k);
        ix::set(
            tree,
            parent,
            HuffmanNode {
                // Wrapping matches the reference, which relies on unsigned
                // wraparound for histograms that saturate a 32-bit counter.
                total_count: left_count.wrapping_add(right_count),
                // Node indices stay below 2 * 704 + 1, so they fit i16.
                index_left: usize_low_i16(left),
                index_right_or_value: usize_low_i16(right),
            },
        );
        ix::set(tree, parent.saturating_add(1), HuffmanNode::SENTINEL);
    }
    n.saturating_mul(2).saturating_sub(1)
}

/// Takes the lighter of the next leaf `tree[*i]` and the next parent
/// `tree[*j]`, preferring the leaf on a tie, and advances past it; returns
/// its index and count.
#[inline]
fn take_lighter(tree: &[HuffmanNode], i: &mut usize, j: &mut usize) -> (usize, u32) {
    let leaf_count = ix::at(tree, *i).total_count;
    let parent_count = ix::at(tree, *j).total_count;
    if leaf_count <= parent_count {
        let index = *i;
        *i = index.saturating_add(1);
        (index, leaf_count)
    } else {
        let index = *j;
        *j = index.saturating_add(1);
        (index, parent_count)
    }
}

/// Builds a depth-limited Huffman code over `data[..length]`.
///
/// `tree` is node scratch that grows to fit the used symbols; `depth` must
/// hold at least `length` entries.
pub(crate) fn create_huffman_tree(
    data: &[u32],
    length: usize,
    tree_limit: i32,
    tree: &mut Vec<HuffmanNode>,
    depth: &mut [u8],
) {
    let mut count_limit: u32 = 1;
    loop {
        let (nodes, n) = sort_leaves(data, length, count_limit, tree);
        if n == 1 {
            let value = nodes.first().map_or(-1, |node| node.index_right_or_value);
            ix::set(depth, i32_to_usize(i32::from(value)), 1);
            return;
        }

        let root = merge_nodes(nodes, n);
        if set_depth(root, nodes, depth, tree_limit) {
            return;
        }
        count_limit = count_limit.wrapping_mul(2);
    }
}

/// Reverses the low `num_bits` bits of `bits`.
fn reverse_bits(num_bits: usize, bits: u16) -> u16 {
    let mut bits = bits;
    let mut retval = usize::from(ix::at(&REVERSE_LUT, usize::from(bits & 0x0F)));
    let mut i = 4;
    while i < num_bits {
        retval <<= 4;
        bits >>= 4;
        retval |= usize::from(ix::at(&REVERSE_LUT, usize::from(bits & 0x0F)));
        i = i.saturating_add(4);
    }
    // At most 16 reversed bits remain after the shift, as in C's `uint16_t`.
    usize_low_u16(retval >> (num_bits.wrapping_neg() & 0x03))
}

/// Code lengths are below this.
const MAX_HUFFMAN_BITS: usize = 16;

/// Turns canonical bit depths into the bit patterns Brotli expects.
pub(crate) fn convert_bit_depths_to_symbols(depth: &[u8], len: usize, bits: &mut [u16]) {
    let depth = ix::head(depth, len);
    let mut bl_count = [0u16; MAX_HUFFMAN_BITS];
    let mut next_code = [0u16; MAX_HUFFMAN_BITS];
    let mut nonzero = [0u16; 704];
    let mut n = 0usize;
    super::scan::for_each_nonzero_u8(depth, |i, d| {
        if let Some(count) = bl_count.get_mut(usize::from(d) & 15) {
            *count = count.wrapping_add(1);
        }
        if let Some(slot) = nonzero.get_mut(n) {
            // Symbol indices are below 704.
            *slot = usize_low_u16(i);
        }
        n = n.saturating_add(1);
    });
    bl_count[0] = 0;
    let mut code = 0u16;
    for (next, &count) in next_code.iter_mut().skip(1).zip(&bl_count) {
        // C's `uint16_t` arithmetic.
        code = code.wrapping_add(count) << 1;
        *next = code;
    }
    if n <= nonzero.len() {
        for &i in ix::head(&nonzero, n) {
            let i = usize::from(i);
            assign_code(bits, &mut next_code, i, usize::from(ix::at(depth, i)) & 15);
        }
        return;
    }
    for (i, &d) in depth.iter().enumerate() {
        if d != 0 {
            assign_code(bits, &mut next_code, i, usize::from(d));
        }
    }
}

/// Gives symbol `i` of depth `d` the next code of that depth.
#[inline]
fn assign_code(bits: &mut [u16], next_code: &mut [u16; MAX_HUFFMAN_BITS], i: usize, d: usize) {
    ix::set(bits, i, reverse_bits(d, ix::at(next_code, d)));
    if let Some(next) = next_code.get_mut(d) {
        *next = next.wrapping_add(1);
    }
}

/// Scratch buffers for the RLE form of a code-length sequence.
struct CodeLengthRuns {
    symbols: [u8; NUM_COMMAND_SYMBOLS],
    extra_bits: [u8; NUM_COMMAND_SYMBOLS],
    len: usize,
}

impl CodeLengthRuns {
    const fn new() -> Self {
        Self {
            symbols: [0; NUM_COMMAND_SYMBOLS],
            extra_bits: [0; NUM_COMMAND_SYMBOLS],
            len: 0,
        }
    }

    fn push(&mut self, symbol: u8, extra: u8) {
        if self.len < NUM_COMMAND_SYMBOLS {
            ix::set(&mut self.symbols, self.len, symbol);
            ix::set(&mut self.extra_bits, self.len, extra);
            self.len = self.len.saturating_add(1);
        }
    }

    fn reverse(&mut self, start: usize) {
        ix::sub_mut(&mut self.symbols, start..self.len).reverse();
        ix::sub_mut(&mut self.extra_bits, start..self.len).reverse();
    }

    /// The run symbols and their extra bits.
    fn entries(&self) -> impl Iterator<Item = (u8, u8)> {
        let symbols = ix::head(&self.symbols, self.len);
        let extra_bits = ix::head(&self.extra_bits, self.len);
        symbols.iter().copied().zip(extra_bits.iter().copied())
    }

    /// Emits `repetitions` copies of a non-zero `value`.
    fn write_repetitions(&mut self, previous_value: u8, value: u8, mut repetitions: usize) {
        if previous_value != value {
            self.push(value, 0);
            repetitions = repetitions.saturating_sub(1);
        }
        if repetitions == 7 {
            self.push(value, 0);
            repetitions = repetitions.saturating_sub(1);
        }
        if repetitions < 3 {
            for _ in 0..repetitions {
                self.push(value, 0);
            }
            return;
        }
        let start = self.len;
        repetitions = repetitions.saturating_sub(3);
        loop {
            self.push(
                low_u8(REPEAT_PREVIOUS_CODE_LENGTH),
                low_u8(repetitions & 0x3),
            );
            repetitions >>= 2;
            if repetitions == 0 {
                break;
            }
            repetitions = repetitions.saturating_sub(1);
        }
        self.reverse(start);
    }

    /// Emits `repetitions` zero code lengths.
    fn write_zero_repetitions(&mut self, mut repetitions: usize) {
        if repetitions == 11 {
            self.push(0, 0);
            repetitions = repetitions.saturating_sub(1);
        }
        if repetitions < 3 {
            for _ in 0..repetitions {
                self.push(0, 0);
            }
            return;
        }
        let start = self.len;
        repetitions = repetitions.saturating_sub(3);
        loop {
            self.push(low_u8(REPEAT_ZERO_CODE_LENGTH), low_u8(repetitions & 0x7));
            repetitions >>= 3;
            if repetitions == 0 {
                break;
            }
            repetitions = repetitions.saturating_sub(1);
        }
        self.reverse(start);
    }
}

/// Decides whether run-length coding pays off for zero and non-zero lengths.
fn decide_over_rle_use(depth: &[u8], length: usize) -> (bool, bool) {
    let depth = ix::head(depth, length);
    let mut total_reps_zero = 0usize;
    let mut total_reps_non_zero = 0usize;
    let mut count_reps_zero = 1usize;
    let mut count_reps_non_zero = 1usize;
    let mut i = 0usize;
    while i < depth.len() {
        let value = ix::at(depth, i);
        // A run in range is at least one long; `max` only guards the loop.
        let reps = super::scan::run_end_u8(depth, i).saturating_sub(i).max(1);
        if reps >= 3 && value == 0 {
            total_reps_zero = total_reps_zero.saturating_add(reps);
            count_reps_zero = count_reps_zero.saturating_add(1);
        }
        if reps >= 4 && value != 0 {
            total_reps_non_zero = total_reps_non_zero.saturating_add(reps);
            count_reps_non_zero = count_reps_non_zero.saturating_add(1);
        }
        i = i.saturating_add(reps);
    }
    (
        total_reps_non_zero > count_reps_non_zero.saturating_mul(2),
        total_reps_zero > count_reps_zero.saturating_mul(2),
    )
}

/// Builds the RLE representation of `depth[..length]`.
fn write_huffman_tree(depth: &[u8], length: usize) -> CodeLengthRuns {
    let mut runs = CodeLengthRuns::new();
    let mut previous_value = INITIAL_REPEATED_CODE_LENGTH;

    let depth = ix::head(depth, length);
    let depth = ix::head(depth, super::scan::trim_zeros_u8(depth));

    let (use_rle_for_non_zero, use_rle_for_zero) = if length > 50 {
        decide_over_rle_use(depth, depth.len())
    } else {
        (false, false)
    };

    let mut i = 0usize;
    while i < depth.len() {
        let value = ix::at(depth, i);
        let mut reps = 1usize;
        if (value != 0 && use_rle_for_non_zero) || (value == 0 && use_rle_for_zero) {
            // A run in range is at least one long; `max` only guards the loop.
            reps = super::scan::run_end_u8(depth, i).saturating_sub(i).max(1);
        }
        if value == 0 {
            runs.write_zero_repetitions(reps);
        } else {
            runs.write_repetitions(previous_value, value, reps);
            previous_value = value;
        }
        i = i.saturating_add(reps);
    }
    runs
}

/// Stores the code that compresses the code-length alphabet itself.
fn store_code_length_code(
    num_codes: i32,
    bitdepth: &[u8; CODE_LENGTH_CODES],
    w: &mut BitWriter<'_, impl ByteBuffer + ?Sized>,
) {
    let codes_to_store = if num_codes > 1 {
        STORAGE_ORDER
            .iter()
            .rposition(|&order| ix::at(bitdepth, order) != 0)
            .map_or(0, |last| last.saturating_add(1))
    } else {
        CODE_LENGTH_CODES
    };
    let mut skip_some = 0usize;
    let [first, second, third, ..] = STORAGE_ORDER;
    if ix::at(bitdepth, first) == 0 && ix::at(bitdepth, second) == 0 {
        skip_some = if ix::at(bitdepth, third) == 0 { 3 } else { 2 };
    }
    w.write(2, usize_to_u64(skip_some));
    for &order in ix::sub(&STORAGE_ORDER, skip_some..codes_to_store) {
        let l = usize::from(ix::at(bitdepth, order));
        w.write(
            u32::from(ix::at(&CODE_LENGTH_HUFFMAN_DEPTHS, l)),
            u64::from(ix::at(&CODE_LENGTH_HUFFMAN_SYMBOLS, l)),
        );
    }
}

/// Serialises `depths[..num]` as a Brotli prefix-code description.
pub(crate) fn store_huffman_tree(
    depths: &[u8],
    num: usize,
    tree: &mut Vec<HuffmanNode>,
    w: &mut BitWriter<'_, impl ByteBuffer + ?Sized>,
) {
    let runs = write_huffman_tree(depths, num);

    let mut histogram = [0u32; CODE_LENGTH_CODES];
    for (symbol, _) in runs.entries() {
        if let Some(count) = histogram.get_mut(usize::from(symbol)) {
            *count = count.saturating_add(1);
        }
    }

    let mut used = histogram
        .iter()
        .enumerate()
        .filter(|&(_, &count)| count != 0)
        .map(|(i, _)| i);
    let first_used = used.next();
    let num_codes: i32 = match (first_used, used.next()) {
        (None, _) => 0,
        (Some(_), None) => 1,
        (Some(_), Some(_)) => 2,
    };
    let code = first_used.unwrap_or(0);

    let mut bitdepth = [0u8; CODE_LENGTH_CODES];
    let mut symbols = [0u16; CODE_LENGTH_CODES];
    create_huffman_tree(&histogram, CODE_LENGTH_CODES, 5, tree, &mut bitdepth);
    convert_bit_depths_to_symbols(&bitdepth, CODE_LENGTH_CODES, &mut symbols);

    store_code_length_code(num_codes, &bitdepth, w);

    if num_codes == 1 {
        ix::set(&mut bitdepth, code, 0);
    }

    for (symbol, extra) in runs.entries() {
        let code_ix = usize::from(symbol);
        w.write(
            u32::from(ix::at(&bitdepth, code_ix)),
            u64::from(ix::at(&symbols, code_ix)),
        );
        if code_ix == REPEAT_PREVIOUS_CODE_LENGTH {
            w.write(2, u64::from(extra));
        } else if code_ix == REPEAT_ZERO_CODE_LENGTH {
            w.write(3, u64::from(extra));
        }
    }
}

/// Stores a "simple" prefix code of up to four symbols.
fn store_simple_code(
    depth: &[u8],
    symbols: &mut [usize; 4],
    count: usize,
    max_bits: u32,
    w: &mut BitWriter<'_, impl ByteBuffer + ?Sized>,
) {
    w.write(2, 1);
    w.write(2, usize_to_u64(count.saturating_sub(1)));
    for i in 0..count {
        for j in i.saturating_add(1)..count {
            let depth_of = |k: usize| ix::at(depth, ix::at(symbols, k));
            if depth_of(j) < depth_of(i)
                && let Some((head, tail)) = symbols.split_at_mut_checked(j)
                && let (Some(left), Some(right)) = (head.get_mut(i), tail.first_mut())
            {
                core::mem::swap(left, right);
            }
        }
    }
    for &symbol in ix::head(symbols, count) {
        w.write(max_bits, usize_to_u64(symbol));
    }
    if count == 4 {
        w.write(1, u64::from(ix::at(depth, symbols[0]) == 1));
    }
}

/// How many histogram entries a code covers, and the alphabet size that
/// sets how many bits a symbol index takes in the simple form.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Alphabet {
    pub(crate) histogram_length: usize,
    pub(crate) alphabet_size: usize,
}

/// Where a built code goes: the depth and the bit pattern of each symbol.
pub(crate) struct CodeTables<'a> {
    pub(crate) depth: &'a mut [u8],
    pub(crate) bits: &'a mut [u16],
}

/// Builds a prefix code from `histogram` and writes its description.
///
/// Mirrors `BuildAndStoreHuffmanTree` from `c/enc/brotli_bit_stream.c`: an
/// alphabet with at most four used symbols gets the compact "simple" form,
/// everything else the run-length coded one. `alphabet.alphabet_size` is only
/// used to work out how many bits a symbol index takes in the simple form,
/// which is why it can differ from `histogram.len()`.
///
/// `code` receives the code, so the caller can then write symbols with it.
pub(crate) fn build_and_store_huffman_tree(
    histogram: &[u32],
    alphabet: Alphabet,
    tree: &mut Vec<HuffmanNode>,
    code: CodeTables<'_>,
    w: &mut BitWriter<'_, impl ByteBuffer + ?Sized>,
) {
    let Alphabet {
        histogram_length,
        alphabet_size,
    } = alphabet;
    let CodeTables { depth, bits } = code;
    let (count, mut symbols) = first_used_symbols(histogram, histogram_length);

    let mut max_bits = 0u32;
    let mut max_bits_counter = alphabet_size.saturating_sub(1);
    while max_bits_counter != 0 {
        max_bits_counter >>= 1;
        max_bits = max_bits.saturating_add(1);
    }

    if count <= 1 {
        w.write(4, 1);
        w.write(max_bits, usize_to_u64(symbols[0]));
        ix::set(depth, symbols[0], 0);
        ix::set(bits, symbols[0], 0);
        return;
    }

    ix::head_mut(depth, histogram_length).fill(0);
    create_huffman_tree(histogram, histogram_length, 15, tree, depth);
    convert_bit_depths_to_symbols(depth, histogram_length, bits);

    if count <= 4 {
        store_simple_code(depth, &mut symbols, count, max_bits, w);
    } else {
        store_huffman_tree(depth, histogram_length, tree, w);
    }
}

/// Counts the used symbols of `histogram[..histogram_length]`, stopping once
/// there are more than five, and returns the count with the first four.
fn first_used_symbols(histogram: &[u32], histogram_length: usize) -> (usize, [usize; 4]) {
    let mut count = 0usize;
    let mut symbols = [0usize; 4];
    for (symbol, &occurrences) in histogram.iter().enumerate().take(histogram_length) {
        if occurrences == 0 {
            continue;
        }
        if count < 4 {
            ix::set(&mut symbols, count, symbol);
        } else if count > 4 {
            break;
        }
        count = count.saturating_add(1);
    }
    (count, symbols)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;

    fn depths_for(histogram: &[u32], limit: i32) -> Vec<u8> {
        let mut tree = vec![HuffmanNode::default(); tree_capacity(histogram.len())];
        let mut depth = vec![0u8; histogram.len()];
        create_huffman_tree(histogram, histogram.len(), limit, &mut tree, &mut depth);
        depth
    }

    fn kraft_sum(depth: &[u8]) -> f64 {
        depth
            .iter()
            .filter(|&&d| d != 0)
            .map(|&d| 0.5f64.powi(i32::from(d)))
            .sum()
    }

    fn reference_merge_nodes(tree: &mut [HuffmanNode], n: usize) -> usize {
        tree[n] = HuffmanNode::SENTINEL;
        tree[n + 1] = HuffmanNode::SENTINEL;

        let mut i = 0usize;
        let mut j = n + 1;
        for k in (1..n).rev() {
            let left = if tree[i].total_count <= tree[j].total_count {
                let index = i;
                i += 1;
                index
            } else {
                let index = j;
                j += 1;
                index
            };
            let right = if tree[i].total_count <= tree[j].total_count {
                let index = i;
                i += 1;
                index
            } else {
                let index = j;
                j += 1;
                index
            };
            let parent = 2 * n - k;
            tree[parent] = HuffmanNode {
                // Wrapping matches the reference, which relies on unsigned
                // wraparound for histograms that saturate a 32-bit counter.
                total_count: tree[left].total_count.wrapping_add(tree[right].total_count),
                index_left: left as i16,
                index_right_or_value: right as i16,
            };
            tree[parent + 1] = HuffmanNode::SENTINEL;
        }
        2 * n - 1
    }

    #[test]
    fn cached_merge_counts_match_reference_ties_wraps_and_unused_suffix() {
        let populations: &[usize] = if cfg!(miri) {
            &[2, 3, 4, 16, 32]
        } else {
            &[2, 3, 4, 16, 32, 128, 704]
        };
        for &count in populations {
            for pattern in 0..3 {
                let mut leaves: Vec<HuffmanNode> = (0..count)
                    .map(|index| {
                        let weight = match pattern {
                            0 => 7,
                            1 => (index * 17 % 29 + 1) as u32,
                            _ => u32::MAX - (index % 5) as u32,
                        };
                        HuffmanNode::leaf(weight, index as i16)
                    })
                    .collect();
                leaves.sort_by_key(|node| node.total_count);
                let untouched = HuffmanNode::leaf(777, -7);
                let mut expected = vec![untouched; tree_capacity(count) + 4];
                expected[..count].copy_from_slice(&leaves);
                let mut actual = expected.clone();
                let expected_root = reference_merge_nodes(&mut expected, count);
                let actual_root = merge_nodes(&mut actual, count);
                assert_eq!(
                    actual_root, expected_root,
                    "count {count}, pattern {pattern}"
                );
                assert_eq!(actual, expected, "count {count}, pattern {pattern}");
                assert!(
                    actual[tree_capacity(count)..]
                        .iter()
                        .all(|&node| node == untouched)
                );
            }
        }
    }

    #[test]
    fn tree_capacity_matches_the_reference_requirement() {
        assert_eq!(tree_capacity(256), 513);
        assert_eq!(tree_capacity(704), 1409);
    }

    #[test]
    fn single_symbol_histogram_gets_depth_one() {
        let depth = depths_for(&[0, 5, 0, 0], 15);
        assert_eq!(depth, vec![0, 1, 0, 0]);
    }

    #[test]
    fn balanced_histogram_produces_a_complete_code() {
        let depth = depths_for(&[1, 1, 1, 1], 15);
        assert_eq!(depth, vec![2, 2, 2, 2]);
        assert!((kraft_sum(&depth) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn skewed_histogram_stays_within_the_depth_limit() {
        let mut histogram = [0u32; 64];
        for (i, slot) in histogram.iter_mut().enumerate() {
            *slot = 1u32 << (i.min(20) as u32);
        }
        let depth = depths_for(&histogram, 15);
        assert!(depth.iter().all(|&d| d <= 15));
        assert!(kraft_sum(&depth) <= 1.0 + 1e-9);
    }

    #[test]
    fn depth_assignment_is_deterministic() {
        let histogram = [3u32, 1, 4, 1, 5, 9, 2, 6];
        assert_eq!(depths_for(&histogram, 15), depths_for(&histogram, 15));
    }

    #[test]
    fn ties_break_by_descending_symbol_index() {
        let low = HuffmanNode::leaf(5, 1);
        let high = HuffmanNode::leaf(5, 3);
        assert!(precedes::<true>(high, low));
        assert!(!precedes::<true>(low, high));
        // The fast literal builder compares counts only, so equal counts never
        // reorder there.
        assert!(!precedes::<false>(low, high));
        assert!(!precedes::<false>(high, low));
    }

    #[test]
    fn depths_match_the_reference_for_a_small_histogram() {
        assert_eq!(depths_for(&[1, 1, 2], 15), vec![2, 2, 1]);
        assert_eq!(depths_for(&[2, 1, 1], 15), vec![1, 2, 2]);
    }

    #[test]
    fn sorting_handles_the_insertion_and_shell_paths() {
        for n in [0usize, 1, 2, 12, 13, 56, 57, 200] {
            let mut items: Vec<HuffmanNode> = (0..n)
                .map(|i| HuffmanNode::leaf(((n - i) % 17) as u32, i as i16))
                .collect();
            sort_items::<true>(&mut items, n);
            for pair in items.windows(2) {
                assert!(!precedes::<true>(pair[1], pair[0]));
            }
        }
    }

    /// The reference's leaf order: used symbols listed by descending index,
    /// then `SortHuffmanTreeItems`.
    fn reference_leaves(data: &[u32], count_limit: u32) -> Vec<HuffmanNode> {
        let mut leaves: Vec<HuffmanNode> = (0..data.len())
            .rev()
            .filter(|&i| data[i] != 0)
            .map(|i| HuffmanNode::leaf(data[i].max(count_limit), i as i16))
            .collect();
        let n = leaves.len();
        sort_items::<true>(&mut leaves, n);
        leaves
    }

    #[test]
    fn count_buckets_are_exact_below_the_cutoff_and_powers_of_two_above() {
        assert_eq!(count_bucket(1), 1);
        assert_eq!(count_bucket(63), 63);
        assert_eq!(count_bucket(64), 64);
        assert_eq!(count_bucket(127), 64);
        assert_eq!(count_bucket(128), 65);
        assert_eq!(count_bucket(u32::MAX), COUNT_BUCKETS - 1);
    }

    #[test]
    fn bucket_sort_orders_leaves_like_the_reference_shell_sort() {
        let mut state = 0x9E37_79B9u32;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        let boundaries = [0, 1, 63, 64, 65, 127, 128, 129, 1 << 20, u32::MAX];
        for length in [1usize, 2, 12, 13, 14, 56, 57, 64, 256, 704] {
            for shape in 0..6 {
                let data: Vec<u32> = (0..length)
                    .map(|_| {
                        let r = next();
                        match shape {
                            0 => r % 4,
                            1 => r % 200,
                            2 => r >> (r % 32),
                            3 => 7,
                            4 => boundaries[r as usize % boundaries.len()],
                            _ => (r % 3) * (r >> 24),
                        }
                    })
                    .collect();
                for count_limit in [1u32, 2, 64, 1 << 20] {
                    let mut tree = Vec::new();
                    let (nodes, n) = sort_leaves(&data, length, count_limit, &mut tree);
                    assert_eq!(
                        &nodes[..n],
                        reference_leaves(&data, count_limit).as_slice(),
                        "length {length}, shape {shape}, count limit {count_limit}"
                    );
                }
            }
        }
    }

    #[test]
    fn reverse_bits_reverses_each_supported_width() {
        assert_eq!(reverse_bits(1, 0b1), 0b1);
        assert_eq!(reverse_bits(2, 0b10), 0b01);
        assert_eq!(reverse_bits(4, 0b1000), 0b0001);
        assert_eq!(reverse_bits(5, 0b10000), 0b00001);
        assert_eq!(reverse_bits(8, 0b1010_0000), 0b0000_0101);
        assert_eq!(reverse_bits(15, 0b100_0000_0000_0000), 1);
    }

    #[test]
    fn canonical_symbols_follow_the_reference_layout() {
        let depth = [2u8, 2, 2, 2];
        let mut bits = [0u16; 4];
        convert_bit_depths_to_symbols(&depth, 4, &mut bits);
        assert_eq!(bits, [0b00, 0b10, 0b01, 0b11]);
    }

    #[test]
    fn unused_symbols_keep_a_zero_bit_pattern() {
        let depth = [0u8, 1, 0, 1];
        let mut bits = [0xFFFFu16; 4];
        convert_bit_depths_to_symbols(&depth, 4, &mut bits);
        assert_eq!(bits[0], 0xFFFF);
        assert_eq!(bits[2], 0xFFFF);
        assert_eq!(bits[1], 0);
        assert_eq!(bits[3], 1);
    }

    #[test]
    fn code_length_runs_collapse_long_stretches() {
        let mut depth = vec![0u8; 256];
        depth[0] = 1;
        depth[255] = 1;
        let runs = write_huffman_tree(&depth, 256);
        assert!(runs.len < 20);
        assert!(runs.symbols[..runs.len].contains(&(REPEAT_ZERO_CODE_LENGTH as u8)));
    }

    #[test]
    fn code_length_runs_use_repeat_previous_for_flat_codes() {
        let depth = vec![8u8; 256];
        let runs = write_huffman_tree(&depth, 256);
        assert!(runs.len < 20);
        assert!(
            runs.symbols[..runs.len].contains(&(REPEAT_PREVIOUS_CODE_LENGTH as u8)),
            "expected a repeat-previous run"
        );
    }

    #[test]
    fn short_alphabets_never_use_run_length_coding() {
        let depth = vec![4u8; 20];
        let runs = write_huffman_tree(&depth, 20);
        assert_eq!(runs.len, 20);
    }

    #[test]
    fn store_huffman_tree_round_trips_a_flat_command_code() {
        let depths = vec![4u8; NUM_COMMAND_SYMBOLS];
        let mut storage = vec![0u8; 4096];
        let mut w = BitWriter::new(&mut storage, 0);
        let mut tree = vec![HuffmanNode::default(); tree_capacity(NUM_COMMAND_SYMBOLS)];
        store_huffman_tree(&depths, NUM_COMMAND_SYMBOLS, &mut tree, &mut w);
        assert!(!w.overflowed());
        assert!(w.position() > 0);
    }

    #[test]
    fn store_huffman_tree_handles_a_single_code_length() {
        let mut depths = vec![0u8; 64];
        depths[3] = 1;
        depths[9] = 1;
        let mut storage = vec![0u8; 1024];
        let mut w = BitWriter::new(&mut storage, 0);
        let mut tree = vec![HuffmanNode::default(); tree_capacity(NUM_COMMAND_SYMBOLS)];
        store_huffman_tree(&depths, 64, &mut tree, &mut w);
        assert!(!w.overflowed());
    }
}

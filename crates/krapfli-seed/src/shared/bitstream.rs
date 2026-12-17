// SPDX-License-Identifier: MIT
//! Writing a meta-block into the bit stream.
//!
//! Ports `c/enc/brotli_bit_stream.c` and `c/enc/block_encoder_inc.h` of the
//! pinned reference (`google/brotli` v1.2.0, commit `028fb5a`): the compressed
//! meta-block header, the block-switch codes, the context maps, the prefix
//! codes and the symbols themselves.
//!
//! Everything here is bit layout defined by RFC 7932, plus the reference's
//! choices where the format leaves room: which prefix code form is used for a
//! small alphabet, how the context map is run-length coded, and how block
//! switches are encoded.

use alloc::vec::Vec;

use super::bits::{BitWriter, ByteBuffer};
use super::block_split::{BlockSplit, MAX_NUMBER_OF_BLOCK_TYPES};
use super::command::Command;
use super::constants::{NUM_COMMAND_SYMBOLS, NUM_LITERAL_SYMBOLS};
use super::distance::DistanceParams;
use super::fast_log::log2_floor_non_zero;
use super::format::{ContextMode, NUM_BLOCK_LEN_SYMBOLS, PREFIX_CODE_RANGES};
use super::huffman::{Alphabet, CodeTables, HuffmanNode, build_and_store_huffman_tree};
use super::metablock::{DISTANCE_CONTEXT_BITS, LITERAL_CONTEXT_BITS, MetaBlockSplit};
use crate::cast::{low_u8, u32_to_usize, usize_low_u32, usize_to_u64};
use crate::ix;

/// Symbols a context map may use (`BROTLI_MAX_CONTEXT_MAP_SYMBOLS`).
const MAX_CONTEXT_MAP_SYMBOLS: usize = MAX_NUMBER_OF_BLOCK_TYPES + 16;

/// Block-type symbols a meta-block may use (`BROTLI_MAX_BLOCK_TYPE_SYMBOLS`).
const MAX_BLOCK_TYPE_SYMBOLS: usize = MAX_NUMBER_OF_BLOCK_TYPES + 2;

/// Bits a run-length symbol occupies in the packed context map.
const CONTEXT_MAP_SYMBOL_BITS: u32 = 9;

/// Returns the prefix code of a block length (`BlockLengthPrefixCode`).
fn block_length_prefix_code(len: u32) -> usize {
    let start: usize = if len >= 177 {
        if len >= 753 { 20 } else { 14 }
    } else if len >= 41 {
        7
    } else {
        0
    };
    // Steps past every following range that still starts at or below `len`.
    let later = ix::sub(
        &PREFIX_CODE_RANGES,
        start.saturating_add(1)..NUM_BLOCK_LEN_SYMBOLS,
    );
    start.saturating_add(
        later
            .iter()
            .take_while(|&&(offset, _)| len >= offset)
            .count(),
    )
}

/// Splits a block length into its prefix code and extra bits.
fn block_length_code(len: u32) -> (usize, u32, u32) {
    let code = block_length_prefix_code(len);
    let (offset, nbits) = ix::at(&PREFIX_CODE_RANGES, code);
    (code, nbits, len.saturating_sub(offset))
}

/// Writes a number between zero and 255 (`StoreVarLenUint8`).
fn store_var_len_uint8(n: usize, w: &mut BitWriter<'_>) {
    if n == 0 {
        w.write(1, 0);
        return;
    }
    let nbits = log2_floor_non_zero(n);
    w.write(1, 1);
    w.write(3, u64::from(nbits));
    w.write(nbits, usize_to_u64(n.saturating_sub(1usize << nbits)));
}

/// Splits a meta-block length into its nibble count and value (`BrotliEncodeMlen`).
fn encode_mlen(length: usize) -> (u64, u32, u64) {
    let lg = if length == 1 {
        1
    } else {
        log2_floor_non_zero(length.saturating_sub(1)).saturating_add(1)
    };
    let mnibbles = (if lg < 16 { 16 } else { lg.saturating_add(3) }) / 4;
    (
        u64::from(mnibbles.saturating_sub(4)),
        mnibbles.saturating_mul(4),
        usize_to_u64(length.saturating_sub(1)),
    )
}

/// Writes the header of a compressed meta-block.
///
/// Mirrors `StoreCompressedMetaBlockHeader`.
pub(crate) fn store_compressed_meta_block_header(
    is_final_block: bool,
    length: usize,
    w: &mut BitWriter<'_>,
) {
    w.write(1, u64::from(is_final_block));
    if is_final_block {
        w.write(1, 0);
    }
    let (nibblesbits, nlenbits, lenbits) = encode_mlen(length);
    w.write(2, nibblesbits);
    w.write(nlenbits, lenbits);
    if !is_final_block {
        w.write(1, 0);
    }
}

/// Writes the header of an uncompressed meta-block.
///
/// Mirrors `BrotliStoreUncompressedMetaBlockHeader`. An uncompressed
/// meta-block can never be the last one, so the caller appends an empty final
/// block after it.
fn store_uncompressed_meta_block_header<B: ByteBuffer + ?Sized>(
    length: usize,
    w: &mut BitWriter<'_, B>,
) {
    w.write(1, 0);
    let (nibblesbits, nlenbits, lenbits) = encode_mlen(length);
    w.write(2, nibblesbits);
    w.write(nlenbits, lenbits);
    w.write(1, 1);
}

/// Tracks the two most recent block types, to code the next one relatively.
///
/// Mirrors `BlockTypeCodeCalculator`.
#[derive(Copy, Clone, Debug)]
struct BlockTypeCodeCalculator {
    last_type: usize,
    second_last_type: usize,
}

impl BlockTypeCodeCalculator {
    /// Returns a calculator in the state the format assumes at a block start.
    const fn new() -> Self {
        Self {
            last_type: 1,
            second_last_type: 0,
        }
    }

    /// Returns the code for switching to `block_type`.
    fn next(&mut self, block_type: u8) -> usize {
        let block_type = usize::from(block_type);
        let type_code = if block_type == self.last_type.saturating_add(1) {
            1
        } else if block_type == self.second_last_type {
            0
        } else {
            block_type.saturating_add(2)
        };
        self.second_last_type = self.last_type;
        self.last_type = block_type;
        type_code
    }
}

/// Prefix codes for block types and block lengths (`BlockSplitCode`).
struct BlockSplitCode {
    calculator: BlockTypeCodeCalculator,
    type_depths: [u8; MAX_BLOCK_TYPE_SYMBOLS],
    type_bits: [u16; MAX_BLOCK_TYPE_SYMBOLS],
    length_depths: [u8; NUM_BLOCK_LEN_SYMBOLS],
    length_bits: [u16; NUM_BLOCK_LEN_SYMBOLS],
}

impl BlockSplitCode {
    /// Returns an unpopulated code.
    fn new() -> Self {
        Self {
            calculator: BlockTypeCodeCalculator::new(),
            type_depths: [0; MAX_BLOCK_TYPE_SYMBOLS],
            type_bits: [0; MAX_BLOCK_TYPE_SYMBOLS],
            length_depths: [0; NUM_BLOCK_LEN_SYMBOLS],
            length_bits: [0; NUM_BLOCK_LEN_SYMBOLS],
        }
    }

    /// Writes one block switch (`StoreBlockSwitch`).
    fn store_block_switch(
        &mut self,
        block_len: u32,
        block_type: u8,
        is_first_block: bool,
        w: &mut BitWriter<'_>,
    ) {
        let typecode = self.calculator.next(block_type);
        if !is_first_block {
            w.write(
                u32::from(ix::at(&self.type_depths, typecode)),
                u64::from(ix::at(&self.type_bits, typecode)),
            );
        }
        let (lencode, nextra, extra) = block_length_code(block_len);
        w.write(
            u32::from(ix::at(&self.length_depths, lencode)),
            u64::from(ix::at(&self.length_bits, lencode)),
        );
        w.write(nextra, u64::from(extra));
    }
}

/// Builds and writes the block-type and block-length codes of a split.
///
/// Mirrors `BuildAndStoreBlockSplitCode`.
fn build_and_store_block_split_code(
    split: &BlockSplit,
    tree: &mut Vec<HuffmanNode>,
    code: &mut BlockSplitCode,
    w: &mut BitWriter<'_>,
) {
    let num_types = split.num_types;
    let mut type_histo = [0u32; MAX_BLOCK_TYPE_SYMBOLS];
    let mut length_histo = [0u32; NUM_BLOCK_LEN_SYMBOLS];
    let mut calculator = BlockTypeCodeCalculator::new();
    let types = ix::head(&split.types, split.num_blocks);
    let lengths = ix::head(&split.lengths, split.num_blocks);
    for (index, (&block_type, &length)) in types.iter().zip(lengths).enumerate() {
        let type_code = calculator.next(block_type);
        if index != 0 {
            increment(&mut type_histo, type_code);
        }
        increment(&mut length_histo, block_length_prefix_code(length));
    }
    store_var_len_uint8(num_types.saturating_sub(1), w);
    if num_types > 1 {
        build_and_store_huffman_tree(
            &type_histo,
            Alphabet {
                histogram_length: num_types.saturating_add(2),
                alphabet_size: num_types.saturating_add(2),
            },
            tree,
            CodeTables {
                depth: &mut code.type_depths,
                bits: &mut code.type_bits,
            },
            w,
        );
        build_and_store_huffman_tree(
            &length_histo,
            Alphabet {
                histogram_length: NUM_BLOCK_LEN_SYMBOLS,
                alphabet_size: NUM_BLOCK_LEN_SYMBOLS,
            },
            tree,
            CodeTables {
                depth: &mut code.length_depths,
                bits: &mut code.length_bits,
            },
            w,
        );
        code.store_block_switch(ix::at(&split.lengths, 0), ix::at(&split.types, 0), true, w);
    }
}

/// Adds one to `histogram[index]`, ignoring an index past the end.
#[inline]
fn increment(histogram: &mut [u32], index: usize) {
    if let Some(count) = histogram.get_mut(index) {
        *count = count.saturating_add(1);
    }
}

/// Returns the index of `value` in `v`, or its length when absent.
fn index_of(v: &[u8], value: u8) -> usize {
    v.iter()
        .position(|&entry| entry == value)
        .unwrap_or(v.len())
}

/// Moves `v[index]` to the front, shifting everything before it up.
fn move_to_front(v: &mut [u8], index: usize) {
    if let Some(prefix) = v.get_mut(..=index) {
        #[allow(
            clippy::disallowed_methods,
            reason = "the prefix holds `index + 1` elements, so a rotation by one cannot panic"
        )]
        prefix.rotate_right(1);
    }
}

/// Recodes a context map so that recently used indices become small.
///
/// Mirrors `MoveToFrontTransform`.
fn move_to_front_transform(input: &[u32], output: &mut Vec<u32>) {
    output.clear();
    if input.is_empty() {
        return;
    }
    let max_value = input.iter().copied().max().unwrap_or(0);
    // Indices below 256 and context-map values below 256 fit a byte; the
    // MTF position is below 256 too, so it fits u32.
    let mut values = core::array::from_fn::<_, 256, _>(low_u8);
    let mtf = ix::head_mut(&mut values, u32_to_usize(max_value).saturating_add(1));
    for &value in input {
        let index = index_of(mtf, low_u8(u32_to_usize(value)));
        output.push(usize_low_u32(index));
        move_to_front(mtf, index);
    }
}

/// Replaces runs of zeros with run-length prefix codes.
///
/// Mirrors `RunLengthCodeZeros`. The low nine bits of an output word are the
/// symbol and the rest are its extra bits. Returns the number of symbols
/// produced and the run-length prefix actually used.
fn run_length_code_zeros(v: &mut Vec<u32>, max_run_length_prefix: u32) -> (usize, u32) {
    let in_size = v.len();
    let max_reps = longest_zero_run(v);
    let max_prefix = if max_reps > 0 {
        log2_floor_non_zero(u32_to_usize(max_reps))
    } else {
        0
    };
    let max_prefix = max_prefix.min(max_run_length_prefix);

    // Compacts in place: `out_size` never passes `index`.
    let mut out_size = 0usize;
    let mut index = 0usize;
    while index < in_size {
        let value = ix::at(v, index);
        if value != 0 {
            ix::set(v, out_size, value.saturating_add(max_prefix));
            index = index.saturating_add(1);
            out_size = out_size.saturating_add(1);
            continue;
        }
        let run = ix::tail(v, index)
            .iter()
            .take_while(|&&entry| entry == 0)
            .count();
        index = index.saturating_add(run);
        // A run is no longer than the context map, which has far fewer than
        // 2^32 entries.
        out_size = store_zero_run(v, out_size, usize_low_u32(run), max_prefix);
    }
    v.truncate(out_size);
    (out_size, max_prefix)
}

/// The length of the longest run of zeros in `v`.
fn longest_zero_run(v: &[u32]) -> u32 {
    let mut longest = 0u32;
    let mut reps = 0u32;
    for &value in v {
        if value == 0 {
            reps = reps.saturating_add(1);
            longest = longest.max(reps);
        } else {
            reps = 0;
        }
    }
    longest
}

/// Writes the run-length symbols for `reps` zeros at `v[out_size..]`;
/// returns the new output length.
fn store_zero_run(v: &mut [u32], mut out_size: usize, mut reps: u32, max_prefix: u32) -> usize {
    // `max_prefix` is at most 6, so these shifts and codes stay far below
    // 2^32, and a prefix symbol is below 2^CONTEXT_MAP_SYMBOL_BITS.
    let longest = (2u32 << max_prefix).saturating_sub(1);
    while reps != 0 {
        if reps < (2u32 << max_prefix) {
            let run_length_prefix = log2_floor_non_zero(u32_to_usize(reps));
            let extra_bits = reps.saturating_sub(1u32 << run_length_prefix);
            let symbol = run_length_prefix.saturating_add(extra_bits << CONTEXT_MAP_SYMBOL_BITS);
            ix::set(v, out_size, symbol);
            return out_size.saturating_add(1);
        }
        let extra_bits = (1u32 << max_prefix).saturating_sub(1);
        ix::set(
            v,
            out_size,
            max_prefix.saturating_add(extra_bits << CONTEXT_MAP_SYMBOL_BITS),
        );
        reps = reps.saturating_sub(longest);
        out_size = out_size.saturating_add(1);
    }
    out_size
}

/// Scratch buffers the context map encoder reuses.
struct ContextMapArena {
    histogram: [u32; MAX_CONTEXT_MAP_SYMBOLS],
    depths: [u8; MAX_CONTEXT_MAP_SYMBOLS],
    bits: [u16; MAX_CONTEXT_MAP_SYMBOLS],
    rle_symbols: Vec<u32>,
}

impl ContextMapArena {
    /// Returns empty scratch space.
    fn new() -> Self {
        Self {
            histogram: [0; MAX_CONTEXT_MAP_SYMBOLS],
            depths: [0; MAX_CONTEXT_MAP_SYMBOLS],
            bits: [0; MAX_CONTEXT_MAP_SYMBOLS],
            rle_symbols: Vec::new(),
        }
    }
}

/// A context map and the number of context bits per block type.
#[derive(Copy, Clone)]
struct ContextMap<'a> {
    map: &'a [u32],
    bits: usize,
}

impl ContextMapArena {
    /// Writes `context` for `num_clusters` histograms: the trivial map when
    /// it is empty, else the run-length coded one.
    fn store(
        &mut self,
        context: ContextMap<'_>,
        num_clusters: usize,
        tree: &mut Vec<HuffmanNode>,
        w: &mut BitWriter<'_>,
    ) {
        if context.map.is_empty() {
            store_trivial_context_map(self, num_clusters, context.bits, tree, w);
        } else {
            encode_context_map(self, context.map, num_clusters, tree, w);
        }
    }
}

/// Writes a context map (`EncodeContextMap`).
fn encode_context_map(
    arena: &mut ContextMapArena,
    context_map: &[u32],
    num_clusters: usize,
    tree: &mut Vec<HuffmanNode>,
    w: &mut BitWriter<'_>,
) {
    store_var_len_uint8(num_clusters.saturating_sub(1), w);
    if num_clusters == 1 {
        return;
    }

    move_to_front_transform(context_map, &mut arena.rle_symbols);
    let (num_rle_symbols, max_run_length_prefix) = run_length_code_zeros(&mut arena.rle_symbols, 6);
    arena.histogram.fill(0);
    let symbol_mask = (1u32 << CONTEXT_MAP_SYMBOL_BITS) - 1;
    for &symbol in &arena.rle_symbols {
        increment(&mut arena.histogram, u32_to_usize(symbol & symbol_mask));
    }

    let use_rle = max_run_length_prefix > 0;
    w.write(1, u64::from(use_rle));
    if use_rle {
        w.write(4, u64::from(max_run_length_prefix.saturating_sub(1)));
    }
    let alphabet = num_clusters.saturating_add(u32_to_usize(max_run_length_prefix));
    build_and_store_huffman_tree(
        &arena.histogram,
        Alphabet {
            histogram_length: alphabet,
            alphabet_size: alphabet,
        },
        tree,
        CodeTables {
            depth: &mut arena.depths,
            bits: &mut arena.bits,
        },
        w,
    );
    for &rle_symbol in arena.rle_symbols.iter().take(num_rle_symbols) {
        let symbol = rle_symbol & symbol_mask;
        let extra = rle_symbol >> CONTEXT_MAP_SYMBOL_BITS;
        w.write(
            u32::from(ix::at(&arena.depths, u32_to_usize(symbol))),
            u64::from(ix::at(&arena.bits, u32_to_usize(symbol))),
        );
        if symbol > 0 && symbol <= max_run_length_prefix {
            w.write(symbol, u64::from(extra));
        }
    }
    // Inverse move-to-front is always used.
    w.write(1, 1);
}

/// Writes the context map that gives every block type its own histogram.
///
/// Mirrors `StoreTrivialContextMap`.
fn store_trivial_context_map(
    arena: &mut ContextMapArena,
    num_types: usize,
    context_bits: usize,
    tree: &mut Vec<HuffmanNode>,
    w: &mut BitWriter<'_>,
) {
    store_var_len_uint8(num_types.saturating_sub(1), w);
    if num_types <= 1 {
        return;
    }
    let repeat_code = context_bits.saturating_sub(1);
    // `repeat_code` is a bit count below 64, and `1 << repeat_code` is at
    // least 1.
    let repeat_bits = (1usize << repeat_code).wrapping_sub(1);
    let alphabet_size = num_types.saturating_add(repeat_code);
    ix::head_mut(&mut arena.histogram, alphabet_size).fill(0);
    w.write(1, 1);
    w.write(4, usize_to_u64(repeat_code.saturating_sub(1)));
    // At most 256 block types.
    ix::set(&mut arena.histogram, repeat_code, usize_low_u32(num_types));
    arena.histogram[0] = 1;
    // `num_types > 1`, so `context_bits < alphabet_size`.
    ix::sub_mut(&mut arena.histogram, context_bits..alphabet_size).fill(1);
    build_and_store_huffman_tree(
        &arena.histogram,
        Alphabet {
            histogram_length: alphabet_size,
            alphabet_size,
        },
        tree,
        CodeTables {
            depth: &mut arena.depths,
            bits: &mut arena.bits,
        },
        w,
    );
    for index in 0..num_types {
        let code = if index == 0 {
            0
        } else {
            index.saturating_add(context_bits).saturating_sub(1)
        };
        w.write(
            u32::from(ix::at(&arena.depths, code)),
            u64::from(ix::at(&arena.bits, code)),
        );
        w.write(
            u32::from(ix::at(&arena.depths, repeat_code)),
            u64::from(ix::at(&arena.bits, repeat_code)),
        );
        w.write(usize_low_u32(repeat_code), usize_to_u64(repeat_bits));
    }
    w.write(1, 1);
}

/// Writes the symbols of one stream, switching prefix codes at block borders.
///
/// Mirrors `BlockEncoder`.
struct BlockEncoder<'a> {
    histogram_length: usize,
    block_types: &'a [u8],
    block_lengths: &'a [u32],
    split_code: BlockSplitCode,
    block_ix: usize,
    block_len: usize,
    entropy_ix: usize,
    depths: &'a mut Vec<u8>,
    bits: &'a mut Vec<u16>,
}

impl<'a> BlockEncoder<'a> {
    /// Creates an encoder for the stream `split` describes.
    fn new(
        histogram_length: usize,
        split: &'a BlockSplit,
        depths: &'a mut Vec<u8>,
        bits: &'a mut Vec<u16>,
    ) -> Self {
        Self {
            histogram_length,
            block_types: &split.types,
            block_lengths: &split.lengths,
            split_code: BlockSplitCode::new(),
            block_ix: 0,
            block_len: if split.num_blocks == 0 {
                0
            } else {
                u32_to_usize(ix::at(&split.lengths, 0))
            },
            entropy_ix: 0,
            depths,
            bits,
        }
    }

    /// Builds and writes the code that describes this stream's block switches.
    fn build_and_store_block_switch_codes(
        &mut self,
        split: &BlockSplit,
        tree: &mut Vec<HuffmanNode>,
        w: &mut BitWriter<'_>,
    ) {
        build_and_store_block_split_code(split, tree, &mut self.split_code, w);
    }

    /// Builds and writes one prefix code per histogram.
    ///
    /// Mirrors `BuildAndStoreEntropyCodes`.
    fn build_and_store_entropy_codes<const N: usize>(
        &mut self,
        histograms: &[super::histogram::Histogram<N>],
        alphabet_size: usize,
        tree: &mut Vec<HuffmanNode>,
        w: &mut BitWriter<'_>,
    ) {
        let table_size = histograms.len().saturating_mul(self.histogram_length);
        self.depths.clear();
        self.depths.resize(table_size, 0);
        self.bits.clear();
        self.bits.resize(table_size, 0);
        for (index, histogram) in histograms.iter().enumerate() {
            let offset = index.saturating_mul(self.histogram_length);
            build_and_store_huffman_tree(
                &histogram.data,
                Alphabet {
                    histogram_length: self.histogram_length,
                    alphabet_size,
                },
                tree,
                CodeTables {
                    depth: ix::tail_mut(self.depths, offset),
                    bits: ix::tail_mut(self.bits, offset),
                },
                w,
            );
        }
    }

    /// Opens the next block when the current one has run out.
    fn advance_block<F: FnOnce(u8) -> usize>(&mut self, entropy_ix: F, w: &mut BitWriter<'_>) {
        if self.block_len != 0 {
            return;
        }
        self.block_ix = self.block_ix.saturating_add(1);
        let block_len = ix::at(self.block_lengths, self.block_ix);
        let block_type = ix::at(self.block_types, self.block_ix);
        self.block_len = u32_to_usize(block_len);
        self.entropy_ix = entropy_ix(block_type);
        self.split_code
            .store_block_switch(block_len, block_type, false, w);
    }

    /// Writes one symbol with the current block's code (`StoreSymbol`).
    fn store_symbol(&mut self, symbol: usize, w: &mut BitWriter<'_>) {
        let histogram_length = self.histogram_length;
        self.advance_block(
            |block_type| usize::from(block_type).saturating_mul(histogram_length),
            w,
        );
        self.block_len = self.block_len.saturating_sub(1);
        self.write_code(self.entropy_ix.saturating_add(symbol), w);
    }

    /// Writes the code word at `slot` of the code tables.
    #[inline]
    fn write_code(&self, slot: usize, w: &mut BitWriter<'_>) {
        w.write(
            u32::from(ix::at(self.depths, slot)),
            u64::from(ix::at(self.bits, slot)),
        );
    }

    /// Writes one symbol in `context` (`StoreSymbolWithContext`).
    fn store_symbol_with_context(
        &mut self,
        symbol: usize,
        context: usize,
        context_map: ContextMap<'_>,
        w: &mut BitWriter<'_>,
    ) {
        self.advance_block(|block_type| usize::from(block_type) << context_map.bits, w);
        self.block_len = self.block_len.saturating_sub(1);
        let histo_ix = u32_to_usize(ix::at(
            context_map.map,
            self.entropy_ix.saturating_add(context),
        ));
        let slot = histo_ix
            .saturating_mul(self.histogram_length)
            .saturating_add(symbol);
        self.write_code(slot, w);
    }
}

/// Scratch state the meta-block writer reuses between blocks.
/// Default construction defers allocation until a code needs its buffers.
#[derive(Default)]
pub(crate) struct MetaBlockWriter {
    tree: Vec<HuffmanNode>,
    arena: Option<ContextMapArena>,
    literal_depth: Vec<u8>,
    literal_bits: Vec<u16>,
    command_depth: Vec<u8>,
    command_bits: Vec<u16>,
    distance_depth: Vec<u8>,
    distance_bits: Vec<u16>,
}

impl MetaBlockWriter {
    /// Writes a meta-block with block splitting and context modelling.
    ///
    /// Mirrors `BrotliStoreMetaBlock`.
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors BrotliStoreMetaBlock, whose parameters are all needed"
    )]
    pub(crate) fn store_meta_block(
        &mut self,
        input: &[u8],
        start_pos: usize,
        length: usize,
        mask: usize,
        prev_byte: u8,
        prev_byte2: u8,
        is_last: bool,
        context_mode: ContextMode,
        dist: &DistanceParams,
        commands: &[Command],
        mb: &MetaBlockSplit,
        w: &mut BitWriter<'_>,
    ) {
        let num_distance_symbols = u32_to_usize(dist.alphabet_size_max);
        let num_effective_distance_symbols = u32_to_usize(dist.alphabet_size_limit);

        store_compressed_meta_block_header(is_last, length, w);

        let Self {
            tree,
            arena,
            literal_depth,
            literal_bits,
            command_depth,
            command_bits,
            distance_depth,
            distance_bits,
        } = self;
        let mut encoders = SymbolEncoders {
            literal: BlockEncoder::new(
                NUM_LITERAL_SYMBOLS,
                &mb.literal_split,
                literal_depth,
                literal_bits,
            ),
            command: BlockEncoder::new(
                NUM_COMMAND_SYMBOLS,
                &mb.command_split,
                command_depth,
                command_bits,
            ),
            distance: BlockEncoder::new(
                num_effective_distance_symbols,
                &mb.distance_split,
                distance_depth,
                distance_bits,
            ),
        };

        encoders
            .literal
            .build_and_store_block_switch_codes(&mb.literal_split, tree, w);
        encoders
            .command
            .build_and_store_block_switch_codes(&mb.command_split, tree, w);
        encoders
            .distance
            .build_and_store_block_switch_codes(&mb.distance_split, tree, w);

        w.write(2, u64::from(dist.postfix_bits));
        w.write(4, u64::from(dist.num_direct >> dist.postfix_bits));
        for _ in 0..mb.literal_split.num_types {
            w.write(2, context_mode.code());
        }

        let arena = arena.get_or_insert_with(ContextMapArena::new);
        let literal_map = ContextMap {
            map: &mb.literal_context_map,
            bits: LITERAL_CONTEXT_BITS,
        };
        let distance_map = ContextMap {
            map: &mb.distance_context_map,
            bits: DISTANCE_CONTEXT_BITS,
        };
        arena.store(literal_map, mb.literal_histograms.len(), tree, w);
        arena.store(distance_map, mb.distance_histograms.len(), tree, w);

        encoders.build_and_store_entropy_codes(mb, num_distance_symbols, tree, w);

        let mut source = LiteralSource {
            input,
            mask,
            pos: start_pos,
            prev_byte,
            prev_byte2,
            context_mode,
        };
        for command in commands {
            encoders.store_command(command, (literal_map, distance_map), &mut source, w);
        }
        if is_last {
            w.jump_to_byte_boundary();
        }
    }
}

/// The three symbol streams of a meta-block.
struct SymbolEncoders<'a> {
    literal: BlockEncoder<'a>,
    command: BlockEncoder<'a>,
    distance: BlockEncoder<'a>,
}

/// The input the literals come from, with the position of the next one and
/// the two bytes before it.
struct LiteralSource<'a> {
    input: &'a [u8],
    mask: usize,
    pos: usize,
    prev_byte: u8,
    prev_byte2: u8,
    context_mode: ContextMode,
}

impl LiteralSource<'_> {
    /// The byte at `pos`, which then advances past it.
    #[inline]
    fn next(&mut self) -> u8 {
        let literal = ix::at(self.input, self.pos & self.mask);
        self.pos = self.pos.saturating_add(1);
        literal
    }
}

impl SymbolEncoders<'_> {
    /// Builds and writes the prefix codes of all three streams.
    fn build_and_store_entropy_codes(
        &mut self,
        mb: &MetaBlockSplit,
        num_distance_symbols: usize,
        tree: &mut Vec<HuffmanNode>,
        w: &mut BitWriter<'_>,
    ) {
        self.literal.build_and_store_entropy_codes(
            &mb.literal_histograms,
            NUM_LITERAL_SYMBOLS,
            tree,
            w,
        );
        self.command.build_and_store_entropy_codes(
            &mb.command_histograms,
            NUM_COMMAND_SYMBOLS,
            tree,
            w,
        );
        self.distance.build_and_store_entropy_codes(
            &mb.distance_histograms,
            num_distance_symbols,
            tree,
            w,
        );
    }

    /// Writes one command with its literals and distance; `maps` are the
    /// literal and distance context maps.
    #[inline]
    fn store_command(
        &mut self,
        command: &Command,
        maps: (ContextMap<'_>, ContextMap<'_>),
        source: &mut LiteralSource<'_>,
        w: &mut BitWriter<'_>,
    ) {
        let (literal_map, distance_map) = maps;
        self.command
            .store_symbol(usize::from(command.cmd_prefix), w);
        let (nbits, bits) = command.extra_bits();
        w.write(nbits, bits);
        self.store_literals(command.insert_len, literal_map, source, w);
        source.pos = source.pos.saturating_add(u32_to_usize(command.copy_len()));
        if command.copy_len() == 0 {
            return;
        }
        // C's `size_t` arithmetic: the masked result is a ring position.
        source.prev_byte2 = ix::at(source.input, source.pos.wrapping_sub(2) & source.mask);
        source.prev_byte = ix::at(source.input, source.pos.wrapping_sub(1) & source.mask);
        if command.cmd_prefix < 128 {
            return;
        }
        let dist_code = usize::from(command.distance_code());
        if distance_map.map.is_empty() {
            self.distance.store_symbol(dist_code, w);
        } else {
            self.distance.store_symbol_with_context(
                dist_code,
                command.distance_context(),
                distance_map,
                w,
            );
        }
        w.write(command.distance_extra_bits(), u64::from(command.dist_extra));
    }

    /// Writes `count` literals from `source`.
    #[inline]
    fn store_literals(
        &mut self,
        count: u32,
        literal_map: ContextMap<'_>,
        source: &mut LiteralSource<'_>,
        w: &mut BitWriter<'_>,
    ) {
        if literal_map.map.is_empty() {
            for _ in 0..count {
                let literal = source.next();
                self.literal.store_symbol(usize::from(literal), w);
            }
            return;
        }
        for _ in 0..count {
            let context = source
                .context_mode
                .context(source.prev_byte, source.prev_byte2);
            let literal = source.next();
            self.literal
                .store_symbol_with_context(usize::from(literal), context, literal_map, w);
            source.prev_byte2 = source.prev_byte;
            source.prev_byte = literal;
        }
    }
}

/// Writes the input verbatim as an uncompressed meta-block.
///
/// Mirrors `BrotliStoreUncompressedMetaBlock`. An uncompressed meta-block is
/// never final, so a final empty one is appended when the stream ends here.
pub(crate) fn store_uncompressed_meta_block<B: ByteBuffer + ?Sized>(
    is_final_block: bool,
    input: &[u8],
    position: usize,
    mask: usize,
    len: usize,
    w: &mut BitWriter<'_, B>,
) {
    let mut masked_pos = position & mask;
    let mut len = len;
    store_uncompressed_meta_block_header(len, w);
    w.jump_to_byte_boundary();

    // `mask + 1` is the window size; a mask of every bit set means the caller
    // is handing over a flat buffer that cannot wrap.
    if let Some(window_size) = mask.checked_add(1)
        && masked_pos.saturating_add(len) > window_size
    {
        let head = window_size.saturating_sub(masked_pos);
        if let Some(slice) = input.get(masked_pos..masked_pos.saturating_add(head)) {
            w.write_bytes(slice);
        }
        len = len.saturating_sub(head);
        masked_pos = 0;
    }
    if let Some(slice) = input.get(masked_pos..masked_pos.saturating_add(len)) {
        w.write_bytes(slice);
    }
    w.prepare_storage();

    if is_final_block {
        w.write(1, 1);
        w.write(1, 1);
        w.jump_to_byte_boundary();
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    reason = "test code may use panicking and unbounded-allocation std APIs"
)]
mod tests {
    use super::*;

    #[test]
    fn block_length_codes_cover_their_ranges() {
        for &(offset, nbits) in &PREFIX_CODE_RANGES {
            let last = offset + (1u32 << nbits) - 1;
            let (code, extra_bits, extra) = block_length_code(offset);
            assert_eq!(PREFIX_CODE_RANGES[code].0, offset);
            assert_eq!(extra_bits, nbits);
            assert_eq!(extra, 0);
            let (code, _, extra) = block_length_code(last.min(1 << 24));
            assert!(code < NUM_BLOCK_LEN_SYMBOLS);
            assert!(extra < (1u32 << PREFIX_CODE_RANGES[code].1));
        }
    }

    #[test]
    fn meta_block_lengths_use_the_narrowest_nibble_count() {
        assert_eq!(encode_mlen(1), (0, 16, 0));
        assert_eq!(encode_mlen(1 << 16), (0, 16, (1 << 16) - 1));
        assert_eq!(encode_mlen((1 << 16) + 1), (1, 20, 1 << 16));
        assert_eq!(encode_mlen(1 << 20), (1, 20, (1 << 20) - 1));
        assert_eq!(encode_mlen((1 << 20) + 1), (2, 24, 1 << 20));
        assert_eq!(encode_mlen(1 << 24), (2, 24, (1 << 24) - 1));
    }

    fn written(bits: impl FnOnce(&mut BitWriter<'_>)) -> (Vec<u8>, usize) {
        let mut storage = vec![0u8; 4096];
        let mut w = BitWriter::new(&mut storage, 0);
        bits(&mut w);
        let position = w.position();
        assert!(!w.overflowed());
        (storage, position)
    }

    #[test]
    fn var_len_uint8_round_trips_its_range() {
        for n in 0usize..256 {
            let (_, position) = written(|w| store_var_len_uint8(n, w));
            if n == 0 {
                assert_eq!(position, 1);
            } else {
                let nbits = log2_floor_non_zero(n);
                assert_eq!(position, 1 + 3 + nbits as usize);
            }
        }
    }

    #[test]
    fn block_type_codes_track_the_two_last_types() {
        let mut calculator = BlockTypeCodeCalculator::new();
        // The first switch to type 0 is "the second last type".
        assert_eq!(calculator.next(0), 0);
        // Type 1 follows type 0, so it is the "next type" code.
        assert_eq!(calculator.next(1), 1);
        // Back to 0: the second last type again.
        assert_eq!(calculator.next(0), 0);
        // A jump is spelled out as the type plus two.
        assert_eq!(calculator.next(5), 7);
    }

    #[test]
    fn move_to_front_brings_the_used_index_forward() {
        let mut v = vec![0u8, 1, 2, 3];
        move_to_front(&mut v, 2);
        assert_eq!(v, vec![2, 0, 1, 3]);
        move_to_front(&mut v, 0);
        assert_eq!(v, vec![2, 0, 1, 3]);
    }

    #[test]
    fn the_move_to_front_transform_rewards_repetition() {
        let mut output = Vec::new();
        move_to_front_transform(&[0, 0, 0, 1, 1, 0], &mut output);
        assert_eq!(output, vec![0, 0, 0, 1, 0, 1]);

        move_to_front_transform(&[], &mut output);
        assert_eq!(output, [] as [u32; 0]);
    }

    #[test]
    fn zero_runs_are_replaced_by_prefix_codes() {
        let mut v = vec![0u32; 10];
        let (size, prefix) = run_length_code_zeros(&mut v, 6);
        assert_eq!(size, 1);
        assert_eq!(prefix, 3);
        assert_eq!(v[0] & 0x1FF, 3);
        assert_eq!(v[0] >> 9, 10 - 8);

        let mut v = vec![1u32, 0, 0, 2];
        let (size, prefix) = run_length_code_zeros(&mut v, 6);
        assert_eq!(prefix, 1);
        assert_eq!(size, 3);
        assert_eq!(v[0], 1 + prefix);
        assert_eq!(v[2], 2 + prefix);
    }

    #[test]
    fn a_map_without_zeros_is_left_alone() {
        let mut v = vec![1u32, 2, 3];
        let (size, prefix) = run_length_code_zeros(&mut v, 6);
        assert_eq!(prefix, 0);
        assert_eq!(size, 3);
        assert_eq!(v, vec![1, 2, 3]);
    }

    #[test]
    fn an_uncompressed_meta_block_carries_its_bytes_verbatim() {
        let payload: Vec<u8> = (0..300u32).map(|i| (i % 251) as u8).collect();
        let mut storage = vec![0u8; 4096];
        let mut w = BitWriter::new(&mut storage, 0);
        store_uncompressed_meta_block(false, &payload, 0, usize::MAX, payload.len(), &mut w);
        assert!(!w.overflowed());
        let bytes = w.position() >> 3;
        assert!(bytes >= payload.len());
        // The payload appears byte aligned, after the header.
        let window = &storage[..bytes];
        assert!(
            window
                .windows(payload.len())
                .any(|slice| slice == payload.as_slice())
        );
    }

    #[test]
    fn a_final_uncompressed_meta_block_is_followed_by_an_empty_one() {
        let payload = vec![7u8; 16];
        let mut storage = vec![0u8; 256];
        let mut w = BitWriter::new(&mut storage, 0);
        store_uncompressed_meta_block(true, &payload, 0, usize::MAX, payload.len(), &mut w);
        assert_eq!(w.position() % 8, 0);
        assert!(!w.overflowed());
    }

    #[test]
    fn an_uncompressed_meta_block_wraps_around_the_ring_buffer() {
        let mut ring = vec![0u8; 16];
        for (index, byte) in ring.iter_mut().enumerate() {
            *byte = index as u8;
        }
        let mut storage = vec![0u8; 256];
        let mut w = BitWriter::new(&mut storage, 0);
        // Start near the end of the window, so the copy has to split.
        store_uncompressed_meta_block(false, &ring, 12, 15, 8, &mut w);
        assert!(!w.overflowed());
        let bytes = w.position() >> 3;
        let window = &storage[..bytes];
        assert!(
            window
                .windows(8)
                .any(|slice| slice == [12u8, 13, 14, 15, 0, 1, 2, 3])
        );
    }

    #[test]
    fn a_compressed_header_marks_the_last_block() {
        let (storage, position) = written(|w| store_compressed_meta_block_header(true, 100, w));
        // ISLAST, ISEMPTY, two nibble bits and sixteen length bits.
        assert_eq!(position, 1 + 1 + 2 + 16);
        assert_eq!(storage[0] & 1, 1);

        let (storage, position) = written(|w| store_compressed_meta_block_header(false, 100, w));
        // ISLAST, two nibble bits, sixteen length bits and ISUNCOMPRESSED.
        assert_eq!(position, 1 + 2 + 16 + 1);
        assert_eq!(storage[0] & 1, 0);
    }
}

// SPDX-License-Identifier: MIT
//! The streaming quality 10 and 11 encoder.
//!
//! Ports the quality-ten and quality-eleven arms of `EncodeData` and
//! `WriteMetaBlockInternal` from `c/enc/encode.c` of the pinned reference
//! (`google/brotli` v1.2.0, commit `028fb5a`).
//!
//! A retained kernel selected by `core::dispatch` hands a SIMD token to the
//! match search, and everything below it is monomorphised on that token. Which
//! quality runs, how deep it searches, how many times the splitter refines —
//! all of it was resolved before the encoder was built, so nothing about the
//! machine can reach a decision that shows up in the output.

use alloc::vec::Vec;

use crate::backend::Backend;

use super::h10::BinaryTreeMatcher;
use super::metablock::MetaBlockBuilder;
use super::params::{HqParams, HqQuality};
use super::zopfli::{
    ZopfliState, ZopfliWorkspace, create_hq_zopfli_backward_references,
    create_zopfli_backward_references,
};
use crate::compressor::core::rfc9841::context::SharedContextInner;
use crate::compressor::{BrotliCompressError, BrotliResult, CompressParams};
use crate::shared::bits::{BYTE_PADDING_SLACK, BitWriter, inject_byte_padding};
use crate::shared::bitstream::{MetaBlockWriter, store_uncompressed_meta_block};
use crate::shared::command::{Command, CommandExtension, extend_last_command};
use crate::shared::constants::{OUTPUT_RESERVE_CONST, OUTPUT_SLACK};
use crate::shared::distance::DistanceParams;
use crate::shared::format::ContextMode;
use crate::shared::histogram::{HistogramLiteral, bits_entropy};
use crate::shared::metablock::{MetaBlockSplit, optimize_histograms};
use crate::shared::ringbuffer::{BlockSpan, RingBuffer, Window, wrap_position};

/// Stride the compressibility check samples literals at (`kSampleRate`).
const SAMPLE_RATE: u32 = 13;

/// Bits per byte above which sampled data is stored uncompressed.
const MIN_ENTROPY: f64 = 7.92;

/// Fraction of a block that has to be literals before it is even sampled.
const LITERAL_FRACTION: f64 = 0.99;

/// Streaming encoder for qualities ten and eleven.
///
/// `INDEPENDENT` selects the fragment-only kernels of an independent worker,
/// whose fragments must decode without the ones before them.
pub(crate) struct HqEncoder<const INDEPENDENT: bool = false> {
    /// The host-validated backend every block is dispatched to.
    backend: Backend,
    params: HqParams,
    ringbuffer: RingBuffer,
    matcher: BinaryTreeMatcher,
    is_prepared: bool,
    input_pos: u64,
    last_processed_pos: u64,
    last_flush_pos: u64,
    commands: Vec<Command>,
    references: ZopfliState,
    workspace: ZopfliWorkspace,
    builder: MetaBlockBuilder,
    metablock: MetaBlockSplit,
    saved_dist_cache: [i32; 4],
    prev_byte: u8,
    prev_byte2: u8,
    last_bytes: u16,
    last_bytes_bits: u32,
    is_last_block_emitted: bool,
    finished: bool,
    storage: Vec<u8>,
    writer: MetaBlockWriter,
    output_len: usize,
}

impl<const INDEPENDENT: bool> HqEncoder<INDEPENDENT> {
    /// Creates an encoder for `params`.
    ///
    /// Unlike the lower qualities, no size hint is taken: both qualities use
    /// the same matcher whatever the input size.
    ///
    /// # Errors
    ///
    /// Returns [`BrotliCompressError::UnsupportedQuality`] when the quality is
    /// outside the range this encoder implements.
    pub(crate) fn new(backend: Backend, params: &CompressParams) -> BrotliResult<Self> {
        let resolved = HqParams::new(params)?;
        let (last_bytes, last_bytes_bits) = resolved.window.header();
        let references = ZopfliState::default();
        Ok(Self {
            backend,
            params: resolved,
            ringbuffer: RingBuffer::new(resolved.rb_bits(), resolved.lgblock),
            matcher: BinaryTreeMatcher::new(resolved.lgwin),
            is_prepared: false,
            input_pos: 0,
            last_processed_pos: 0,
            last_flush_pos: 0,
            commands: Vec::new(),
            workspace: ZopfliWorkspace::new(resolved.dist.alphabet_size_limit as usize),
            builder: MetaBlockBuilder::default(),
            metablock: MetaBlockSplit::default(),
            saved_dist_cache: references.dist_cache,
            references,
            prev_byte: 0,
            prev_byte2: 0,
            last_bytes,
            last_bytes_bits,
            is_last_block_emitted: false,
            finished: false,
            storage: Vec::new(),
            writer: MetaBlockWriter::default(),
            output_len: 0,
        })
    }

    /// Returns the largest input this encoder accepts in one call.
    pub(crate) const fn block_size_limit(&self) -> usize {
        self.params.input_block_size()
    }

    /// Returns the parameters this encoder was resolved for.
    ///
    /// A workspace compares these against what a new call would resolve to:
    /// equal parameters mean an equally shaped encoder, so resetting this one
    /// gives the same stream a fresh one would.
    pub(crate) const fn params(&self) -> &HqParams {
        &self.params
    }

    /// Restores the encoder to the state its constructor left it in.
    ///
    /// Every allocation survives. The window, the binary tree and the
    /// per-stream position counters go back to zero; the Zopfli workspace, the
    /// meta-block builder and the writer are per-meta-block state that is
    /// already rebuilt on every use, so nothing there has to be undone.
    pub(crate) fn reset(&mut self) {
        let (last_bytes, last_bytes_bits) = self.params.window.header();
        self.ringbuffer.reset();
        // The binary tree needs no cleaning: `prepare` always refills every
        // bucket, and the forest is only ever entered through one.
        self.is_prepared = false;
        self.input_pos = 0;
        self.last_processed_pos = 0;
        self.last_flush_pos = 0;
        self.commands.clear();
        self.references = ZopfliState::default();
        self.saved_dist_cache = self.references.dist_cache;
        self.prev_byte = 0;
        self.prev_byte2 = 0;
        self.last_bytes = last_bytes;
        self.last_bytes_bits = last_bytes_bits;
        self.is_last_block_emitted = false;
        self.finished = false;
        self.output_len = 0;
    }

    /// Compresses one input block, consulting `attached` for matches.
    ///
    /// The attached context is passed per call rather than held, because it is
    /// the caller's and is only borrowed for the length of one compression.
    /// `None` is exactly [`HqEncoder::encode_block`].
    ///
    /// # Errors
    ///
    /// Returns [`BrotliCompressError::BufferOverflow`] when the scratch buffer
    /// proved too small, which would indicate a bug in the size bound.
    pub(crate) fn encode_block_with(
        &mut self,
        input: &[u8],
        is_last: bool,
        attached: Option<&SharedContextInner>,
    ) -> BrotliResult<&[u8]> {
        debug_assert!(!self.finished);
        debug_assert!(input.len() <= self.block_size_limit());

        self.copy_input_to_ring_buffer(input);
        self.encode_data(is_last, false, attached)?;
        match self.storage.get(..self.output_len) {
            Some(output) => Ok(output),
            None => Err(BrotliCompressError::BufferOverflow),
        }
    }

    /// Compresses `input` and closes the meta-block, leaving the stream open.
    ///
    /// Mirrors `BROTLI_OPERATION_FLUSH`: the buffered input is written out as
    /// a meta-block even when the encoder would rather keep gathering, and the
    /// stream is then realigned to a byte boundary with an empty metadata
    /// block, so everything returned so far decodes to everything fed in so
    /// far.
    ///
    /// Flushing costs ratio at these qualities: the Zopfli search prices a
    /// meta-block from the commands inside it, and a short one prices badly.
    ///
    /// # Errors
    ///
    /// Returns [`BrotliCompressError::BufferOverflow`] when the scratch buffer
    /// proved too small, which would indicate a bug in the size bound.
    pub(crate) fn flush_block(
        &mut self,
        input: &[u8],
        attached: Option<&SharedContextInner>,
    ) -> BrotliResult<&[u8]> {
        debug_assert!(!self.finished);
        debug_assert!(input.len() <= self.block_size_limit());

        self.copy_input_to_ring_buffer(input);
        self.encode_data(false, true, attached)?;

        // `encode_data` may have returned without touching the scratch buffer
        // — a flush with nothing buffered still has to emit the padding, so
        // the buffer has to be able to hold it either way.
        self.reserve_storage(0)?;
        let padded = match self.storage.get_mut(self.output_len..) {
            Some(tail) if tail.len() >= BYTE_PADDING_SLACK => {
                inject_byte_padding(&mut self.last_bytes, &mut self.last_bytes_bits, tail)
            }
            _ => return Err(BrotliCompressError::BufferOverflow),
        };
        self.output_len += padded;
        match self.storage.get(..self.output_len) {
            Some(output) => Ok(output),
            None => Err(BrotliCompressError::BufferOverflow),
        }
    }

    /// Appends `input` to the window (`CopyInputToRingBuffer`).
    fn copy_input_to_ring_buffer(&mut self, input: &[u8]) {
        if input.is_empty() {
            return;
        }
        self.ringbuffer.write(input);
        self.input_pos += input.len() as u64;
        self.ringbuffer.clear_margin();
    }

    /// Marks the input as processed, reporting whether positions wrapped.
    fn update_last_processed_pos(&mut self) -> bool {
        let wrapped_last = wrap_position(self.last_processed_pos);
        let wrapped_input = wrap_position(self.input_pos);
        self.last_processed_pos = self.input_pos;
        wrapped_input < wrapped_last
    }

    /// Makes sure the scratch buffer can hold a meta-block of `size` bytes.
    fn reserve_storage(&mut self, size: usize) -> BrotliResult<()> {
        let Some(reserve) = size
            .checked_mul(2)
            .and_then(|doubled| doubled.checked_add(OUTPUT_RESERVE_CONST))
            .and_then(|reserve| reserve.checked_add(OUTPUT_SLACK))
        else {
            return Err(BrotliCompressError::BufferOverflow);
        };
        if self.storage.len() < reserve {
            // A fresh buffer, as `GetBrotliStorage` allocates: growing in place
            // would copy (and so keep resident) the whole previous buffer, and
            // the writer only reads bytes it wrote. Output still waiting in the
            // buffer is carried over; the rest is freed first.
            self.storage.truncate(self.output_len);
            self.storage.shrink_to_fit();
            let mut fresh = vec![0u8; reserve];
            if let Some(target) = fresh.get_mut(..self.storage.len()) {
                target.copy_from_slice(&self.storage);
            }
            self.storage = fresh;
        }
        Ok(())
    }

    /// Seeds the scratch buffer with the bits carried from the last meta-block.
    fn seed_storage_with_the_partial_byte(&mut self) {
        if let Some(head) = self.storage.get_mut(..2) {
            head[0] = self.last_bytes as u8;
            head[1] = (self.last_bytes >> 8) as u8;
        }
    }

    /// Emits the two bits that close a stream that never had any input.
    fn emit_empty_stream(&mut self) -> BrotliResult<()> {
        self.reserve_storage(0)?;
        self.last_bytes |= 3u16 << self.last_bytes_bits;
        self.last_bytes_bits += 2;
        self.seed_storage_with_the_partial_byte();
        self.output_len = ((self.last_bytes_bits + 7) >> 3) as usize;
        self.finished = true;
        Ok(())
    }

    /// Runs the Zopfli search over the unprocessed input.
    ///
    /// The retained backend is dispatched once here. As in the greedy scan, an
    /// attached prefix is a type-level choice: without one, every `gap`
    /// offset and prefix probe folds away.
    fn create_references(&mut self, span: BlockSpan, attached: Option<&SharedContextInner>) {
        let Self {
            backend,
            params,
            ringbuffer,
            matcher,
            workspace,
            references,
            commands,
            ..
        } = self;
        let data = ringbuffer.buffer();
        let mask = ringbuffer.mask();
        let (bytes, position) = (span.bytes as usize, span.position as usize);
        macro_rules! search {
            ($search:ident, $simd:ident, $prefix:literal) => {
                $search::<_, $prefix, INDEPENDENT>(
                    $simd, bytes, position, data, mask, params, attached, matcher, workspace,
                    references, commands,
                )
            };
        }
        crate::simd::dispatch!(backend, simd => match (
            params.quality,
            attached.is_some()
        ) {
            (HqQuality::Q10, false) => {
                search!(create_zopfli_backward_references, simd, false);
            }
            (HqQuality::Q10, true) => {
                search!(create_zopfli_backward_references, simd, true);
            }
            (HqQuality::Q11, false) => {
                search!(create_hq_zopfli_backward_references, simd, false);
            }
            (HqQuality::Q11, true) => {
                search!(create_hq_zopfli_backward_references, simd, true);
            }
        });
    }

    /// Processes the accumulated input, emitting a meta-block if one is due.
    ///
    /// Mirrors `EncodeData` for qualities ten and eleven.
    fn encode_data(
        &mut self,
        is_last: bool,
        force_flush: bool,
        attached: Option<&SharedContextInner>,
    ) -> BrotliResult<()> {
        self.output_len = 0;
        let delta = self.input_pos - self.last_processed_pos;
        let mut span = BlockSpan {
            position: wrap_position(self.last_processed_pos),
            bytes: delta as u32,
        };

        if delta == 0 {
            if !self.ringbuffer.is_allocated() {
                if is_last {
                    return self.emit_empty_stream();
                }
                return Ok(());
            }
            if !is_last && !force_flush {
                return Ok(());
            }
        }
        if self.is_last_block_emitted {
            return Err(BrotliCompressError::BufferOverflow);
        }
        if is_last {
            self.is_last_block_emitted = true;
        }

        // Theoretical maximum of one command per two bytes, plus room to merge
        // the next block in without reallocating.
        let needed = self.commands.len() + span.bytes as usize / 2 + 1;
        if self.commands.capacity() < needed {
            // Exactly the reference's size: `reserve` would double instead.
            self.commands
                .reserve_exact(needed + span.bytes as usize / 4 + 16 - self.commands.len());
        }

        self.prepare_matcher(span.position as usize, span.bytes as usize, is_last);

        // The context mode is chosen over the whole pending meta-block, not
        // just this input block, and before any command is created.
        let context_mode = {
            let data = self.ringbuffer.buffer();
            let mask = self.ringbuffer.mask();
            self.params.choose_context_mode(
                data,
                wrap_position(self.last_flush_pos) as usize,
                mask,
                (self.input_pos - self.last_flush_pos) as usize,
            )
        };

        // A copy that ran off the end of the previous block continues into
        // this one; growing that command is cheaper than starting a new one.
        if !self.commands.is_empty() && self.references.last_insert_len == 0 {
            let Self {
                backend,
                params,
                ringbuffer,
                references,
                commands,
                last_processed_pos,
                ..
            } = self;
            if let Some(command) = commands.last_mut() {
                let extension = CommandExtension {
                    command,
                    lgwin: params.lgwin,
                    dist: &params.dist,
                    last_distance: references.dist_cache[0],
                    window: Window {
                        data: ringbuffer.buffer(),
                        mask: ringbuffer.mask(),
                    },
                    last_processed_pos: *last_processed_pos,
                    attached,
                    span: &mut span,
                };
                crate::simd::dispatch!(backend, simd => extend_last_command(simd, extension));
            }
        }

        self.create_references(span, attached);

        {
            let max_length = self.params.max_metablock_size();
            let max_literals = max_length / 8;
            let max_commands = max_length / 8;
            let processed_bytes = (self.input_pos - self.last_flush_pos) as usize;
            let next_input_fits_metablock =
                processed_bytes + self.params.input_block_size() <= max_length;
            if !is_last
                && !force_flush
                && next_input_fits_metablock
                && self.references.num_literals < max_literals
                && self.commands.len() < max_commands
            {
                // Merge with the next input block instead.
                if self.update_last_processed_pos() {
                    self.is_prepared = false;
                }
                return Ok(());
            }
        }

        if self.references.last_insert_len > 0 {
            self.commands
                .push(Command::insert_only(self.references.last_insert_len));
            self.references.num_literals += self.references.last_insert_len;
            self.references.last_insert_len = 0;
        }

        if !is_last && self.input_pos == self.last_flush_pos {
            return Ok(());
        }
        debug_assert!(self.input_pos >= self.last_flush_pos);

        let metablock_size = (self.input_pos - self.last_flush_pos) as usize;
        self.reserve_storage(metablock_size)?;
        self.seed_storage_with_the_partial_byte();

        let position = self.write_meta_block(metablock_size, is_last, context_mode)?;

        let complete = position >> 3;
        self.last_bytes = u16::from(self.storage.get(complete).copied().unwrap_or(0));
        self.last_bytes_bits = (position & 7) as u32;
        self.last_flush_pos = self.input_pos;
        if self.update_last_processed_pos() {
            self.is_prepared = false;
        }
        let mask = self.ringbuffer.mask();
        if self.last_flush_pos > 0 {
            self.prev_byte = self
                .ringbuffer
                .buffer()
                .get(((self.last_flush_pos as u32).wrapping_sub(1) as usize) & mask)
                .copied()
                .unwrap_or(0);
        }
        if self.last_flush_pos > 1 {
            self.prev_byte2 = self
                .ringbuffer
                .buffer()
                .get(((self.last_flush_pos as u32).wrapping_sub(2) as usize) & mask)
                .copied()
                .unwrap_or(0);
        }
        self.commands.clear();
        self.references.num_literals = 0;
        self.saved_dist_cache = self.references.dist_cache;
        self.output_len = complete;
        self.finished = is_last;
        Ok(())
    }

    /// Sets the matcher up and hands it the block boundary positions.
    ///
    /// Mirrors `HasherSetup` and `InitOrStitchToPreviousBlock`: a stream whose
    /// first block is also its last is one-shot, and its forest is sized to
    /// the input rather than the window.
    fn prepare_matcher(&mut self, position: usize, input_size: usize, is_last: bool) {
        let Self {
            backend,
            ringbuffer,
            matcher,
            is_prepared,
            ..
        } = self;
        let data = ringbuffer.buffer();
        let mask = ringbuffer.mask();
        if !*is_prepared {
            matcher.prepare(position == 0 && is_last, input_size);
            *is_prepared = true;
        }
        crate::simd::dispatch!(backend, simd => {
            matcher.stitch_to_previous_block(simd, input_size, position, data, mask);
        });
    }

    /// Writes one meta-block, returning the bit position after it.
    ///
    /// Mirrors `WriteMetaBlockInternal` for the high-quality builder.
    fn write_meta_block(
        &mut self,
        bytes: usize,
        is_last: bool,
        context_mode: ContextMode,
    ) -> BrotliResult<usize> {
        let wrapped_last_flush_pos = wrap_position(self.last_flush_pos) as usize;
        let Self {
            params,
            ringbuffer,
            commands,
            references,
            builder,
            saved_dist_cache,
            prev_byte,
            prev_byte2,
            last_bytes_bits,
            storage,
            writer,
            ..
        } = self;
        let data = ringbuffer.buffer();
        let mask = ringbuffer.mask();

        let mut w = BitWriter::new(storage, *last_bytes_bits as usize);
        if bytes == 0 {
            // Write the ISLAST and ISEMPTY bits and stop.
            w.write(2, 3);
            w.align();
            let position = w.position();
            if w.overflowed() {
                return Err(BrotliCompressError::BufferOverflow);
            }
            return Ok(position);
        }

        if !should_compress(
            data,
            mask,
            self.last_flush_pos,
            bytes,
            references.num_literals,
            commands.len(),
        ) {
            references.dist_cache = *saved_dist_cache;
            store_uncompressed_meta_block(
                is_last,
                data,
                wrapped_last_flush_pos,
                mask,
                bytes,
                &mut w,
            );
            let position = w.position();
            if w.overflowed() {
                return Err(BrotliCompressError::BufferOverflow);
            }
            return Ok(position);
        }

        let saved_last_bytes = u16::from(w.byte(1)) << 8 | u16::from(w.byte(0));
        let saved_last_bytes_bits = *last_bytes_bits as usize;

        // The builder re-tunes the distance alphabet for this block and
        // rewrites the commands' prefixes to match, so the writer has to be
        // handed the alphabet it settled on rather than the encoder's.
        let mut block_dist: DistanceParams = params.dist;
        let mb = &mut self.metablock;
        mb.clear();
        builder.build(
            self.backend,
            data,
            wrapped_last_flush_pos,
            mask,
            params,
            *prev_byte,
            *prev_byte2,
            commands,
            context_mode,
            &mut block_dist,
            mb,
        );
        optimize_histograms(block_dist.alphabet_size_limit as usize, mb);
        writer.store_meta_block(
            data,
            wrapped_last_flush_pos,
            bytes,
            mask,
            *prev_byte,
            *prev_byte2,
            is_last,
            context_mode,
            &block_dist,
            commands,
            mb,
            &mut w,
        );

        if bytes + 4 < (w.position() >> 3) {
            // Compressing made it bigger; store the bytes as they are.
            references.dist_cache = *saved_dist_cache;
            w.rewind(saved_last_bytes_bits);
            w.set_byte(0, saved_last_bytes as u8);
            w.set_byte(1, (saved_last_bytes >> 8) as u8);
            store_uncompressed_meta_block(
                is_last,
                data,
                wrapped_last_flush_pos,
                mask,
                bytes,
                &mut w,
            );
        }
        let position = w.position();
        if w.overflowed() {
            return Err(BrotliCompressError::BufferOverflow);
        }
        Ok(position)
    }
}

/// Decides whether a meta-block is worth compressing at all.
///
/// Mirrors `ShouldCompress`. Even at these qualities the reference refuses to
/// spend a prefix code on data its sample says is noise.
fn should_compress(
    data: &[u8],
    mask: usize,
    last_flush_pos: u64,
    bytes: usize,
    num_literals: usize,
    num_commands: usize,
) -> bool {
    if bytes <= 2 {
        return false;
    }
    if num_commands >= (bytes >> 8) + 2 {
        return true;
    }
    if num_literals as f64 <= LITERAL_FRACTION * bytes as f64 {
        return true;
    }
    let mut literal_histo = HistogramLiteral::default();
    let bit_cost_threshold = bytes as f64 * MIN_ENTROPY / f64::from(SAMPLE_RATE);
    let samples = bytes.div_ceil(SAMPLE_RATE as usize);
    let mut pos = last_flush_pos as u32;
    for _ in 0..samples {
        literal_histo.add(usize::from(
            data.get(pos as usize & mask).copied().unwrap_or(0),
        ));
        pos = pos.wrapping_add(SAMPLE_RATE);
    }
    bits_entropy(&literal_histo.data) <= bit_cost_threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tiny_block_is_never_compressed() {
        assert!(!should_compress(&[1, 2], usize::MAX, 0, 2, 2, 0));
    }

    #[test]
    #[cfg_attr(
        miri,
        ignore = "a scalar heuristic over 200 KB, too slow for Miri; it reaches no SIMD kernel"
    )]
    fn random_literals_are_stored_uncompressed() {
        let mut rng = 0x1234_5678u64;
        let data: Vec<u8> = (0..200_000)
            .map(|_| {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                (rng >> 24) as u8
            })
            .collect();
        assert!(!should_compress(
            &data,
            usize::MAX,
            0,
            data.len(),
            data.len(),
            1
        ));
    }
}

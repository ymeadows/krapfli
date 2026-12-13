// SPDX-License-Identifier: MIT
//! Quality routing and the one-shot compression entry points.
//!
//! Uses the shared streaming scheduler and the pinned reference encoder kernels
//! (`google/brotli` v1.2.0, commit `028fb5a`).
//!
//! Three encoder families live below this module: the fast one for qualities
//! zero and one, the greedy one for qualities two to nine, and the
//! high-quality one for qualities ten and eleven. Empty one-shot inputs emit the
//! same header and terminal bits without allocating an unused encoder. Other
//! streams follow the incremental scheduler; no path rewrites the encoding.

use alloc::boxed::Box;

use crate::backend::Backend;

use super::hq::encoder::HqEncoder;
use super::hq::params::HqParams;
use super::rfc9841::context::SharedContextInner;
use crate::compressor::{BrotliCompressError, BrotliResult, CompressParams, QualityLevel};

/// The encoder a quality routes to.
pub(crate) enum Encoder<const INDEPENDENT: bool = false> {
    /// Qualities 10 and 11: Zopfli references and high-quality meta-blocks.
    Hq(Box<HqEncoder<INDEPENDENT>>),
}

impl<const INDEPENDENT: bool> Encoder<INDEPENDENT> {
    /// Creates the encoder `params` asks for.
    ///
    /// `size_hint` is the total input size when it is known; qualities four
    /// and above choose a different match finder above one mebibyte.
    ///
    /// # Errors
    ///
    /// Returns [`BrotliCompressError::UnsupportedQuality`] for a quality no
    /// encoder implements yet.
    pub(crate) fn new(
        backend: Backend,
        params: &CompressParams,
        size_hint: usize,
    ) -> BrotliResult<Self> {
        // krapfli-seed keeps only the quality 10 and 11 encoder; the hint is
        // read only by the lower qualities this crate dropped.
        let _ = size_hint;
        if !matches!(params.quality(), QualityLevel::Q10 | QualityLevel::Q11) {
            return Err(BrotliCompressError::UnsupportedQuality(
                params.quality().into(),
            ));
        }
        Ok(Self::Hq(Box::new(HqEncoder::new(backend, params)?)))
    }

    /// Returns the largest input one [`Encoder::encode_block`] call accepts.
    pub(crate) const fn block_size_limit(&self) -> usize {
        match self {
            Self::Hq(encoder) => encoder.block_size_limit(),
        }
    }

    /// Restores the encoder for another stream with the same parameters.
    ///
    /// Returns `false` when `params` and `size_hint` would not resolve to this
    /// encoder's shape, in which case nothing is touched and the caller has to
    /// build a new one. A greedy encoder keeps its shape across size hints
    /// and windows unless they select another match finder; a new window only
    /// reshapes the ring buffer, keeping its allocation. A `true` return leaves
    /// the encoder exactly as [`Encoder::new`] would have: every allocation
    /// is kept, but no state from the previous stream survives.
    pub(crate) fn reset_for(&mut self, params: &CompressParams, size_hint: usize) -> bool {
        let _ = size_hint;
        match self {
            Self::Hq(encoder) => {
                let Ok(fresh) = HqParams::new(params) else {
                    return false;
                };
                if fresh != *encoder.params() {
                    return false;
                }
                encoder.reset();
                true
            }
        }
    }

    /// Re-aims an encoder that has not encoded any input at `params`' size
    /// hint, the way C's first `EncodeData` sets up its hasher, with storage
    /// sized for `expected_input` bytes (zero if unknown).
    ///
    /// Only the greedy family reads the hint. Its encoder is retargeted in
    /// place when the hint keeps its shape and `expected_input` its match
    /// finder variant, and is otherwise rebuilt; the rebuilt one keeps the
    /// header bits an earlier empty flush may already have written. Either
    /// way its full quick table is allocated here, before the window is.
    ///
    /// # Errors
    ///
    /// Propagates what [`GreedyEncoder::expecting`] reports.
    pub(crate) fn retarget_size_hint(
        &mut self,
        backend: Backend,
        params: &CompressParams,
        expected_input: usize,
    ) -> BrotliResult<()> {
        // Only the greedy family (dropped in krapfli-seed) reads the hint.
        let _ = (backend, params, expected_input);
        Ok(())
    }

    /// Compresses one block, consulting `attached` for matches.
    ///
    /// `None` is exactly [`Encoder::encode_block`]. A non-empty context only
    /// reaches an encoder that can consult one, which
    /// [`check_shared_context`] has already established.
    ///
    /// # Errors
    ///
    /// Propagates [`BrotliCompressError::BufferOverflow`] from the encoders.
    pub(crate) fn encode_block_with(
        &mut self,
        input: &[u8],
        is_last: bool,
        attached: Option<&SharedContextInner>,
    ) -> BrotliResult<&[u8]> {
        match self {
            Self::Hq(encoder) => encoder.encode_block_with(input, is_last, attached),
        }
    }

    /// Compresses one block, closes the meta-block and realigns the stream.
    ///
    /// Mirrors `BROTLI_OPERATION_FLUSH`. Unlike [`Encoder::encode_block`] this
    /// never leaves a meta-block half-gathered, so every byte returned by the
    /// encoder so far decodes to every byte fed into it so far. The stream
    /// stays open: a later [`Encoder::encode_block`] with `is_last` still
    /// terminates it.
    ///
    /// The result is empty only when nothing was buffered and the stream was
    /// already byte-aligned.
    ///
    /// # Errors
    ///
    /// Propagates [`BrotliCompressError::BufferOverflow`] from the encoders.
    pub(crate) fn flush_block(
        &mut self,
        input: &[u8],
        attached: Option<&SharedContextInner>,
    ) -> BrotliResult<&[u8]> {
        match self {
            Self::Hq(encoder) => encoder.flush_block(input, attached),
        }
    }

    /// Returns the bytes this encoder keeps allocated between blocks.
    ///
    /// Counts every owned heap allocation, including boxed state and retained
    /// entropy scratch. Stack fields and borrowed dictionaries are excluded.
    pub(crate) fn retained_bytes(&self) -> usize {
        match self {
            Self::Hq(encoder) => size_of::<HqEncoder<INDEPENDENT>>() + encoder.retained_bytes(),
        }
    }
}

/// A retained encoder, reused when the next call resolves to the same shape.
///
/// This backs the public `Compressor`. It holds one encoder and
/// the backend it was built for; a call whose parameters resolve to that
/// same shape resets it instead of building a new one, and a call that does
/// not replaces it.
#[derive(Default)]
pub(crate) struct EncoderCache {
    /// The retained encoder, absent until the first call fills it.
    encoder: Option<Encoder>,
    /// The backend the retained encoder was built for; a reuse has to agree
    /// on it, since it selects the kernels every block runs.
    backend: Option<Backend>,
}

impl core::fmt::Debug for EncoderCache {
    /// Reports whether an encoder is retained, without naming its type.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EncoderCache")
            .field("retained", &self.encoder.is_some())
            .finish_non_exhaustive()
    }
}

impl EncoderCache {
    /// Returns an encoder for `params`, reusing the retained one if it fits.
    ///
    /// # Errors
    ///
    /// Propagates whatever [`Encoder::new`] reports when a new encoder has to
    /// be built.
    pub(crate) fn acquire(
        &mut self,
        backend: Backend,
        params: &CompressParams,
        size_hint: usize,
    ) -> BrotliResult<&mut Encoder> {
        let reusable = self.backend == Some(backend)
            && self
                .encoder
                .as_mut()
                .is_some_and(|encoder| encoder.reset_for(params, size_hint));
        if !reusable {
            self.encoder = Some(Encoder::new(backend, params, size_hint)?);
            self.backend = Some(backend);
        }
        match self.encoder.as_mut() {
            Some(encoder) => Ok(encoder),
            // Unreachable: the branch above assigns `Some` on every path that
            // did not already hold one.
            None => Err(BrotliCompressError::BufferOverflow),
        }
    }

    /// Returns the bytes the retained encoder keeps allocated.
    pub(crate) fn retained_bytes(&self) -> usize {
        self.encoder.as_ref().map_or(0, Encoder::retained_bytes)
    }

    /// Drops what the retained encoder keeps only for match finders of other
    /// plans, keeping the encoder itself.
    pub(crate) fn release_parked(&mut self) {
        // Only the greedy family (dropped in krapfli-seed) parks match finders.
    }

    /// Returns the retained encoder, if a call has already built one.
    pub(crate) const fn encoder(&mut self) -> Option<&mut Encoder> {
        self.encoder.as_mut()
    }

    /// Drops the retained encoder, so a failed call cannot leak state.
    ///
    /// An encoder is reset on the way in rather than on the way out, so a
    /// mid-stream error would otherwise leave a half-written stream behind for
    /// the next call to reset. Resetting is cheap; forgetting is cheaper and
    /// removes the question.
    pub(crate) fn invalidate(&mut self) {
        self.encoder = None;
        self.backend = None;
    }
}

/// Returns whether `quality` has a match finder that consults a prefix.
///
/// The reference compiles its compound-dictionary search only for the match
/// finders qualities five and above select — `H5`, `H6`, `H40`, `H41`, `H42`,
/// `H55`, `H65` and the binary tree — so a lower quality has nowhere to put a
/// prefix match. Where the reference then silently ignores the dictionary,
/// this crate refuses: a stream compressed without the dictionary it was given
/// decodes perfectly well, so the mistake would stay invisible until a decoder
/// that does attach it produced the wrong bytes.
pub(crate) const fn quality_reads_a_prefix(quality: QualityLevel) -> bool {
    matches!(
        quality,
        QualityLevel::Q5
            | QualityLevel::Q6
            | QualityLevel::Q7
            | QualityLevel::Q8
            | QualityLevel::Q9
            | QualityLevel::Q10
            | QualityLevel::Q11
    )
}

#[cfg(test)]
mod tests {}

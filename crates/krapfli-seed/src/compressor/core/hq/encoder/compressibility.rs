// SPDX-License-Identifier: MIT
//! Whether a meta-block is worth compressing at all.
//!
//! Ports `ShouldCompress` from `c/enc/encode.c` of the pinned reference
//! (`google/brotli` v1.2.0, commit `028fb5a`).

use super::super::cast::{f64_from_usize, u32_low_bits_of_u64, usize_from_u32};
use crate::shared::histogram::{HistogramLiteral, bits_entropy};
use crate::shared::ringbuffer::Window;

/// Stride the compressibility check samples literals at (`kSampleRate`).
const SAMPLE_RATE: u32 = 13;

/// Bits per byte above which sampled data is stored uncompressed.
const MIN_ENTROPY: f64 = 7.92;

/// Fraction of a block that has to be literals before it is even sampled.
const LITERAL_FRACTION: f64 = 0.99;

/// Decides whether a meta-block is worth compressing at all.
///
/// Mirrors `ShouldCompress`. Even at these qualities the reference refuses to
/// spend a prefix code on data its sample says is noise.
pub(super) fn should_compress(
    window: Window<'_>,
    last_flush_pos: u64,
    bytes: usize,
    num_literals: usize,
    num_commands: usize,
) -> bool {
    if bytes <= 2 {
        return false;
    }
    if num_commands >= (bytes >> 8).saturating_add(2) {
        return true;
    }
    if f64_from_usize(num_literals) <= LITERAL_FRACTION * f64_from_usize(bytes) {
        return true;
    }
    let mut literal_histo = HistogramLiteral::default();
    let bit_cost_threshold = f64_from_usize(bytes) * MIN_ENTROPY / f64::from(SAMPLE_RATE);
    let samples = crate::checked::div_ceil(bytes, usize_from_u32(SAMPLE_RATE));
    let mut pos = u32_low_bits_of_u64(last_flush_pos);
    for _ in 0..samples {
        literal_histo.add(usize::from(
            window
                .data
                .get(usize_from_u32(pos) & window.mask)
                .copied()
                .unwrap_or(0),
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
        let window = Window {
            data: &[1, 2],
            mask: usize::MAX,
        };
        assert!(!should_compress(window, 0, 2, 2, 0));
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
        let window = Window {
            data: &data,
            mask: usize::MAX,
        };
        assert!(!should_compress(window, 0, data.len(), data.len(), 1));
    }
}

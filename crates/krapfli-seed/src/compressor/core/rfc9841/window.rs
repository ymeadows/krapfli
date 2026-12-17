// SPDX-License-Identifier: MIT
//! Resolving a stream's window, from the parameters to the header bits.
//!
//! Ports `EncodeWindowBits` and the window half of `SanitizeParams` from
//! `c/enc/encode.c` and `c/enc/quality.h` of the pinned reference
//! (`google/brotli` v1.2.0, commit `028fb5a`), extended with the RFC 9841
//! large-window header.
//!
//! Every encoder family resolves its window through this one module, so the
//! header, the largest backward distance and the amount of history actually
//! kept are always derived from the same decision.

use crate::cast::{u8_to_usize, usize_low_u16};
use crate::compressor::CompressParams;

/// Largest window the encoder keeps history for (`BROTLI_LARGE_MAX_WBITS`).
///
/// RFC 9841 allows a declared window of up to 62 bits, but no encoder needs to
/// remember that much to emit a valid stream: a shorter history only means
/// shorter distances, which every decoder for the declared window accepts. The
/// reference C encoder stops at the same 30 bits, which keeps the two
/// comparable wherever both implement the feature.
pub(crate) const MAX_ENCODER_WINDOW_BITS: usize = 30;

/// The window a stream was resolved to.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) struct ResolvedWindow {
    /// Window size written to the stream header, in bits.
    declared_bits: usize,
    /// Whether the RFC 9841 large-window header is used.
    large: bool,
}

impl ResolvedWindow {
    /// Resolves the window `params` asks for.
    ///
    /// A large window is only ever selected by `WindowBits::large`; it is never
    /// inferred from the size, the quality, the input or the target. No range
    /// check is needed here: `WindowBits` can only be built by a constructor
    /// that already made one.
    pub(crate) const fn new(params: &CompressParams) -> Self {
        Self {
            declared_bits: u8_to_usize(params.lgwin.bits()),
            large: params.lgwin.is_large(),
        }
    }

    /// Returns whether this stream uses the RFC 9841 large-window syntax.
    pub(crate) const fn is_large(self) -> bool {
        self.large
    }

    /// Returns the window the encoder actually keeps history for, in bits.
    ///
    /// This is the declared window for every ordinary stream, and for a large
    /// window it is capped at [`MAX_ENCODER_WINDOW_BITS`] so that a stream may
    /// declare a 62-bit window without the encoder sizing anything to it.
    pub(crate) const fn encoder_bits(self) -> usize {
        if self.declared_bits > MAX_ENCODER_WINDOW_BITS {
            MAX_ENCODER_WINDOW_BITS
        } else {
            self.declared_bits
        }
    }

    /// Encodes the stream header.
    ///
    /// Returns the bits and how many of them there are, in the reference's
    /// `last_bytes` / `last_bytes_bits` form. An ordinary window uses the
    /// RFC 7932 encoding of one, four or seven bits; a large window uses the
    /// fourteen-bit RFC 9841 form: the eight-bit marker `0b00010001` followed
    /// by six bits of window size.
    pub(crate) const fn header(self) -> (u16, u32) {
        let bits = self.declared_bits;
        if self.large {
            return // Window sizes are below 64 bits, so every code below fits u16.
            (((usize_low_u16(bits) & 0x3F) << 8) | 0x11, 14);
        }
        if bits == 16 {
            (0, 1)
        } else if bits == 17 {
            (1, 7)
        } else if bits > 17 {
            (usize_low_u16((bits.saturating_sub(17) << 1) | 0x01), 4)
        } else {
            (usize_low_u16((bits.saturating_sub(8) << 4) | 0x01), 7)
        }
    }
}

#[cfg(test)]
mod tests {}

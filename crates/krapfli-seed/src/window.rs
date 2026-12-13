// SPDX-License-Identifier: MIT
//! Shared window descriptions and validated configuration errors.

use crate::compressor::Quality;

/// Which header a [`Window`] is written with.
///
/// The two are separate syntaxes for the same idea, and a stream carries one or
/// the other. They overlap in size on purpose: a Large Window is asked for by
/// name, never reached by widening a number.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
#[allow(
    dead_code,
    reason = "adopted from mbrotli; some variants serve configurations krapfli-seed never builds"
)]
pub(crate) enum WindowEncoding {
    /// The RFC 7932 header, which expresses `10..=24` bits.
    Standard,
    /// The RFC 9841 Large Window header, which expresses `10..=62` bits.
    Large,
}

/// The sliding window: how wide it is, and which header declares it.
///
/// Both halves live in one value, because they are one decision.
/// `Window::large(22)` and `Window::standard(22)` describe the same size and
/// produce different streams: the header differs, and so does the distance
/// alphabet. There is no separate `large_window` flag to disagree with the
/// size.
///
/// A declaration wider than the encoder retains costs nothing. The encoder
/// keeps at most 30 bits of history whatever the header says — which is where
/// the reference encoder stops too — so a 62-bit window allocates no more than
/// a 30-bit one and emits the same payload behind a different header.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) struct Window {
    /// Base-2 logarithm of the window size.
    bits: u8,
    /// The header that declares it.
    encoding: WindowEncoding,
}

impl Window {
    /// Smallest window either header expresses: 2^10 bytes.
    pub(crate) const MIN_BITS: u8 = 10;

    /// Largest window the RFC 7932 header expresses: 2^24 bytes.
    pub(crate) const MAX_STANDARD_BITS: u8 = 24;

    /// The window used when none is asked for: an ordinary 2^22 bytes.
    pub(crate) const DEFAULT: Self = Self {
        bits: 22,
        encoding: WindowEncoding::Standard,
    };

    /// Creates an ordinary RFC 7932 window from its base-2 logarithm.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::StandardWindow`] outside `10..=24`. A wider
    /// window needs [`Window::large`], which changes the stream header.
    pub(crate) const fn standard(bits: u8) -> Result<Self, ConfigError> {
        if bits < Self::MIN_BITS || bits > Self::MAX_STANDARD_BITS {
            return Err(ConfigError::StandardWindow { requested: bits });
        }
        Ok(Self {
            bits,
            encoding: WindowEncoding::Standard,
        })
    }

    /// Returns the base-2 logarithm of the window size.
    #[must_use]
    pub(crate) const fn bits(self) -> u8 {
        self.bits
    }

    /// Returns the header this window is written with.
    #[must_use]
    pub(crate) const fn encoding(self) -> WindowEncoding {
        self.encoding
    }
}

impl Default for Window {
    /// Returns [`Window::DEFAULT`].
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Error returned when a configuration cannot be expressed or cannot be used.
///
/// Every variant is a decision the caller made, reported before any input is
/// touched: an individually illegal value from the type that would have held
/// it, and a jointly meaningless combination from
/// `Compressor::new` when compression is enabled.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
#[non_exhaustive]
#[allow(
    dead_code,
    reason = "adopted from mbrotli; some variants serve configurations krapfli-seed never builds"
)]
pub(crate) enum ConfigError {
    /// A quality outside the `0..=11` the format defines.
    Quality {
        /// The quality that was asked for.
        requested: u8,
    },
    /// A window outside the `10..=24` the RFC 7932 header expresses.
    StandardWindow {
        /// The window size that was asked for, in bits.
        requested: u8,
    },
    /// A window outside the `10..=62` the RFC 9841 header expresses.
    LargeWindow {
        /// The window size that was asked for, in bits.
        requested: u8,
    },
    /// A block size outside the `16..=24` the encoder accepts.
    BlockBits {
        /// The block size that was asked for, in bits.
        requested: u8,
    },
    /// More than three distance postfix bits.
    DistancePostfixBits {
        /// The number of postfix bits that was asked for.
        requested: u8,
    },
    /// More than one hundred and twenty direct distance codes.
    DirectDistanceCodes {
        /// The number of direct codes that was asked for.
        requested: u16,
    },
    /// Direct codes that are not a whole number of postfix groups.
    MisalignedDistanceCodes {
        /// The number of postfix bits that was asked for.
        postfix_bits: u8,
        /// The number of direct codes that was asked for.
        direct_codes: u16,
    },
    /// A Large Window at a quality whose distance model cannot carry one.
    ///
    /// Qualities zero, one and two may write distances through a code built for
    /// the RFC 7932 alphabet. The reference silently drops the request; this
    /// crate refuses it, because a stream that quietly stopped being a Large
    /// Window stream is invisible until a decoder disagrees.
    LargeWindowUnsupportedForQuality {
        /// The quality that was asked for.
        quality: Quality,
    },
}

impl core::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Quality { requested } => write!(
                f,
                "quality {requested} is outside the 0..=11 the format defines"
            ),
            Self::StandardWindow { requested } => write!(
                f,
                "an ordinary window of {requested} bits is outside the 10..=24 RFC 7932 expresses"
            ),
            Self::LargeWindow { requested } => write!(
                f,
                "a large window of {requested} bits is outside the 10..=62 RFC 9841 expresses"
            ),
            Self::BlockBits { requested } => write!(
                f,
                "a block size of {requested} bits is outside the 16..=24 the encoder accepts"
            ),
            Self::DistancePostfixBits { requested } => write!(
                f,
                "{requested} distance postfix bits is more than the 3 RFC 7932 allows"
            ),
            Self::DirectDistanceCodes { requested } => write!(
                f,
                "{requested} direct distance codes is more than the 120 RFC 7932 allows"
            ),
            Self::MisalignedDistanceCodes {
                postfix_bits,
                direct_codes,
            } => write!(
                f,
                "{direct_codes} direct distance codes is not a whole number of \
         1 << {postfix_bits} groups the header can hold"
            ),
            Self::LargeWindowUnsupportedForQuality { quality } => {
                write!(f, "quality {} cannot carry a large window", quality.get())
            }
        }
    }
}

impl core::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_errors_name_the_value_and_the_range() {
        let cases = [
            (ConfigError::Quality { requested: 12 }, "quality 12"),
            (
                ConfigError::StandardWindow { requested: 9 },
                "window of 9 bits",
            ),
            (
                ConfigError::LargeWindow { requested: 63 },
                "large window of 63 bits",
            ),
            (
                ConfigError::BlockBits { requested: 15 },
                "block size of 15 bits",
            ),
            (
                ConfigError::DistancePostfixBits { requested: 4 },
                "4 distance postfix bits",
            ),
            (
                ConfigError::DirectDistanceCodes { requested: 121 },
                "121 direct distance codes",
            ),
            (
                ConfigError::MisalignedDistanceCodes {
                    postfix_bits: 1,
                    direct_codes: 3,
                },
                "3 direct distance codes is not a whole number of 1 << 1 groups",
            ),
        ];
        for (error, text) in cases {
            assert!(error.to_string().contains(text), "{error}");
        }
        assert!(Window::standard(9).is_err());
        assert_eq!(Window::default(), Window::DEFAULT);
    }
}

// SPDX-License-Identifier: MIT
//! The error every RFC 9841 feature reports through, inside the crate.
//!
//! This module is private. RFC 9841's caller-facing surface is the
//! [`dictionary`](super::dictionary) module and the Large Window arm of
//! [`Window`](super::Window); what lives here is the low-level error the
//! encoders and the prepared-dictionary builder raise, which the public
//! [`DictionaryError`](super::dictionary::DictionaryError) and
//! [`EncodeError`](super::EncodeError) are built from.

/// Error raised by the RFC 9841 machinery below the public API.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
#[allow(
    dead_code,
    reason = "adopted from mbrotli; some variants serve configurations krapfli-seed never builds"
)]
pub(crate) enum SharedBrotliError {
    /// The requested quality has no Large Window implementation.
    ///
    /// Qualities zero, one and two write distances through a static entropy
    /// model built for the RFC 7932 alphabet, so they cannot carry the wider
    /// one. The public API refuses this combination when a `Compressor` is
    /// built, so an encoder only ever raises it as an internal invariant.
    UnsupportedLargeWindow {
        /// The numeric quality that was asked for.
        quality: usize,
    },
    /// More than fifteen prefix dictionaries were attached to one dictionary.
    ///
    /// RFC 9841 gives a distance no way to say which of a sixteenth
    /// dictionary's bytes it meant, so the limit is the format's.
    TooManyPrefixDictionaries {
        /// How many attachments the builder was given.
        attached: usize,
        /// How many it may hold.
        limit: usize,
    },
    /// One attachment, or the whole logical prefix, is larger than allowed.
    DictionaryTooLarge {
        /// How many bytes were offered.
        bytes: u64,
        /// How many were allowed.
        limit: u64,
    },
    /// Preparing the dictionary would allocate more than the limit allows.
    ///
    /// Reported from an upper bound computed before anything is built, so the
    /// allocation the limit refused is never actually made.
    SharedContextTooLarge {
        /// The predicted allocation.
        bytes: u64,
        /// How many bytes were allowed.
        limit: u64,
    },
}

impl core::fmt::Display for SharedBrotliError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::UnsupportedLargeWindow { quality } => write!(
                f,
                "Quality level {quality} does not implement large window Brotli"
            ),
            Self::TooManyPrefixDictionaries { attached, limit } => write!(
                f,
                "A prepared dictionary holds at most {limit} attachments, not {attached}"
            ),
            Self::DictionaryTooLarge { bytes, limit } => write!(
                f,
                "A shared dictionary of {bytes} bytes exceeds the limit of {limit}"
            ),
            Self::SharedContextTooLarge { bytes, limit } => write!(
                f,
                "Preparing a dictionary would allocate {bytes} bytes, past the limit of {limit}"
            ),
        }
    }
}

impl core::error::Error for SharedBrotliError {}

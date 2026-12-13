// SPDX-License-Identifier: MIT
/// What a codec keeps allocated between operations.
///
/// Reuse is the point of a `Compressor`, so the default is to keep everything.
/// A caller compressing occasionally, or juggling many compressors, can trade
/// that back for memory.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
#[allow(
    dead_code,
    reason = "adopted from mbrotli; some variants serve configurations krapfli-seed never builds"
)]
pub(crate) enum RetentionPolicy {
    /// Keep every buffer, so repeated operations allocate only what the
    /// first streams grow into.
    #[default]
    Aggressive,
    /// Keep only what the current configuration needs.
    ///
    /// Differs from [`RetentionPolicy::Aggressive`] when the configuration
    /// changes: the encoder built for the old one is released at that moment
    /// rather than when the next operation replaces it.
    CurrentConfig,
    /// Keep buffers while they fit inside a ceiling, and release them when not.
    ///
    /// Storage kept only to speed up switching between match finders is
    /// released first; the rest goes only if that is not enough.
    Bounded {
        /// The most the compressor may retain, in bytes.
        max_bytes: usize,
    },
    /// Keep nothing: release the encoder after every operation.
    ReleaseAll,
}

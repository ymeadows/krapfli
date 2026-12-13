// SPDX-License-Identifier: MIT
//! The stateful, reusable encoder.

use alloc::vec::Vec;

use super::config::{ConfigError, EncoderConfig};
use super::core::driver::{EncoderCache, quality_reads_a_prefix};
use super::dictionary::PreparedDictionary;
use super::error::EncodeError;
use super::session::{EncoderSession, StreamConfig};

use crate::RetentionPolicy;

/// A reusable Brotli encoder.
///
/// A compressor owns its configuration, the instruction set it resolved once at
/// construction, and every buffer the encoders need. All of that is reused:
/// a call at a given shape allocates nothing an earlier one did not already
/// pay for, except that a match finder may take its full table on the
/// second stream once the compressor has shown it is reused.
///
/// Every encoding method takes `&mut self`, because every one of them advances
/// state the compressor owns. That is deliberate: one compressor belongs to one
/// worker, and the borrow checker is what says so. For parallel compression,
/// build one compressor per worker — a lock around a single one would serialise
/// the compression itself, not merely the access. An immutable
/// [`PreparedDictionary`] can be shared by all of them.
///
/// There is no lock, no atomic and no interior mutability inside a compressor.
///
/// # Examples
///
/// Repeated compression into a reused destination, which is the shape the whole
/// type is built around:
#[derive(Debug)]
pub(crate) struct Compressor {
    /// The host-validated backend, resolved once.
    backend: super::Backend,
    /// The validated configuration every operation runs under.
    config: EncoderConfig,
    /// What to keep between operations.
    retention: RetentionPolicy,
    /// The retained encoder.
    pub(crate) workspace: EncoderCache,
    /// Input accepted by a session but not yet handed to the encoder.
    pub(crate) staging: Vec<u8>,
    /// Initialized output backing storage retained across stream deliveries.
    pub(crate) pending: Vec<u8>,
    /// End of completed encoded bytes; storage beyond this offset is not output.
    pub(crate) pending_end: usize,
    /// How much of [`Compressor::pending`] has already been delivered.
    pub(crate) served: usize,
    /// Whether a session is, or was left, in flight.
    pub(crate) active: bool,
}

impl Compressor {
    /// Creates a compressor for `config`.
    ///
    /// Validates the whole configuration, resolves the instruction set once,
    /// and creates an empty workspace. Nothing large is allocated: the match
    /// finder and the window are built when the first operation shows how much
    /// input there is.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] for a combination that is individually legal but
    /// jointly meaningless — today, a Large Window at quality zero, one or two,
    /// whose distance model cannot carry one.
    #[inline]
    pub(crate) fn new(config: EncoderConfig) -> Result<Self, ConfigError> {
        Self::builder(config).build()
    }

    /// Starts building a compressor whose retention policy is chosen too.
    #[must_use]
    pub(crate) const fn builder(config: EncoderConfig) -> CompressorBuilder {
        CompressorBuilder {
            config,
            retention: RetentionPolicy::Aggressive,
            backend: None,
        }
    }

    /// Starts an incremental stream.
    ///
    /// The session borrows the compressor for as long as it lives. See
    /// [`EncoderSession`] for how the two differ from the one-shot entry
    /// points.
    ///
    /// # Errors
    ///
    /// Returns [`EncodeError::UnsupportedStreamOffset`] for a non-zero stream
    /// offset, [`EncodeError::AbandonedSession`] when a previous session was
    /// leaked rather than dropped, and propagates encoder construction
    /// failures.
    pub(crate) fn start(
        &mut self,
        stream: StreamConfig,
    ) -> Result<EncoderSession<'_, 'static>, EncodeError> {
        let limit = self.begin(None, stream)?;
        Ok(EncoderSession::new(self, None, limit, stream))
    }

    /// Returns how many bytes this compressor is keeping allocated.
    ///
    /// Counts the retained encoder — its window, match finder, command and
    /// output buffers — together with the streaming staging buffers. It does
    /// not count a dictionary, which the compressor does not own.
    #[must_use]
    pub(crate) fn retained_bytes(&self) -> usize {
        self.workspace.retained_bytes() + self.staging.capacity() + self.pending.capacity()
    }

    /// Applies `policy` once, without changing the compressor's own policy.
    pub(crate) fn trim(&mut self, policy: RetentionPolicy) {
        let release = match policy {
            RetentionPolicy::Aggressive | RetentionPolicy::CurrentConfig => false,
            RetentionPolicy::Bounded { max_bytes } => {
                // Storage kept for match finders of other plans goes first: it
                // only speeds up a plan switch, and dropping it may keep the
                // rest of the workspace within the bound.
                if self.retained_bytes() > max_bytes {
                    self.workspace.release_parked();
                }
                self.retained_bytes() > max_bytes
            }
            RetentionPolicy::ReleaseAll => true,
        };
        if release {
            self.workspace.invalidate();
            self.staging = Vec::new();
            self.pending = Vec::new();
            self.pending_end = 0;
            self.served = 0;
        }
    }

    /// Prepares the compressor for a new session and returns its block size.
    pub(crate) fn begin(
        &mut self,
        dictionary: Option<&PreparedDictionary>,
        stream: StreamConfig,
    ) -> Result<usize, EncodeError> {
        self.ensure_available()?;
        // mbrotli accepts a stream offset only with its `experimental`
        // feature, which krapfli-seed dropped.
        if stream.stream_offset() != 0 {
            return Err(EncodeError::UnsupportedStreamOffset {
                offset: stream.stream_offset(),
            });
        }
        if dictionary.is_some() {
            self.check_dictionary()?;
        }

        let params = self.stream_params(stream, stream.input_size().hint())?;
        let limit = match self.workspace.acquire(self.backend, &params, 0) {
            Ok(encoder) => encoder.block_size_limit(),
            Err(error) => {
                self.workspace.invalidate();
                return Err(EncodeError::from_core(error, 0));
            }
        };

        self.staging.clear();
        self.pending_end = 0;
        self.served = 0;
        if self.staging.capacity() < limit {
            self.staging
                .try_reserve(limit)
                .map_err(|_| EncodeError::AllocationFailed { requested: limit })?;
        }
        self.active = true;
        Ok(limit)
    }

    /// Re-aims the active stream's encoder at the size hint C's
    /// `UpdateSizeHint` infers for a stream of unknown length, with storage
    /// sized for `expected_input` bytes (zero while the total is unknown).
    ///
    /// Runs before the stream first encodes any input.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::begin`] would for the same stream, and
    /// [`EncodeError::InternalInvariant`] when the session has no encoder.
    pub(crate) fn resolve_size_hint(
        &mut self,
        stream: StreamConfig,
        size_hint: usize,
        expected_input: usize,
    ) -> Result<(), EncodeError> {
        let params = self.stream_params(stream, size_hint)?;
        let backend = self.backend;
        let Some(encoder) = self.workspace.encoder() else {
            return Err(EncodeError::InternalInvariant {
                detail: "a session outlived the encoder it was started with",
            });
        };
        encoder
            .retarget_size_hint(backend, &params, expected_input)
            .map_err(|error| EncodeError::from_core(error, 0))
    }

    /// Lowers the configuration for `stream`, expecting `size_hint` bytes.
    fn stream_params(
        &self,
        stream: StreamConfig,
        size_hint: usize,
    ) -> Result<super::internal::CompressParams, EncodeError> {
        let params = self.config.lower(Some(size_hint));
        let _ = stream;
        Ok(params)
    }

    /// Refuses to start anything while an abandoned session is unaccounted for.
    const fn ensure_available(&self) -> Result<(), EncodeError> {
        if self.active {
            return Err(EncodeError::AbandonedSession);
        }
        Ok(())
    }

    /// Refuses a dictionary at a quality whose match finder cannot read one.
    const fn check_dictionary(&self) -> Result<(), EncodeError> {
        if quality_reads_a_prefix(self.config.quality().level()) {
            return Ok(());
        }
        Err(EncodeError::DictionaryUnsupportedForQuality {
            quality: self.config.quality(),
        })
    }

    /// Applies the retention policy once an operation has finished.
    pub(crate) fn finish_operation(&mut self) {
        self.trim(self.retention);
    }
}

/// Builds a [`Compressor`], choosing what it keeps and which backend it uses.
#[derive(Debug)]
pub(crate) struct CompressorBuilder {
    /// The configuration the compressor will encode under.
    config: EncoderConfig,
    /// What the compressor will keep between operations.
    retention: RetentionPolicy,
    /// The backend to pin, when the caller chose one.
    backend: Option<super::Backend>,
}

impl CompressorBuilder {
    /// Validates the configuration and creates the compressor.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] for a configuration [`Compressor::new`] would
    /// also refuse.
    #[inline]
    pub(crate) fn build(self) -> Result<Compressor, ConfigError> {
        self.config.validate()?;
        Ok(Compressor {
            backend: self.backend.unwrap_or_default(),
            config: self.config,
            retention: self.retention,
            workspace: EncoderCache::default(),
            staging: Vec::new(),
            pending: Vec::new(),
            pending_end: 0,
            served: 0,
            active: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compressor::config::Quality;

    fn compressor(quality: Quality) -> Compressor {
        Compressor::new(EncoderConfig::default().with_quality(quality)).expect("a legal config")
    }

    #[test]
    fn a_dictionary_is_refused_below_the_quality_that_can_read_one() {
        for quality in 0u8..=11 {
            let encoder = compressor(Quality::try_from(quality).expect("legal"));
            let outcome = encoder.check_dictionary();
            if quality >= 5 {
                assert!(outcome.is_ok(), "q{quality} refused a dictionary");
            } else {
                assert!(
                    matches!(
                        outcome,
                        Err(EncodeError::DictionaryUnsupportedForQuality { .. })
                    ),
                    "q{quality} accepted a dictionary"
                );
            }
        }
    }
}

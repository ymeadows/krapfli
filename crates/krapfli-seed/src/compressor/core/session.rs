// SPDX-License-Identifier: MIT
//! Public-session ownership and error boundary over the shared block state machine.

use super::stream::{Buffers, Destination, Output, Phase, StreamState};
use crate::compressor::dictionary::PreparedDictionary;
use crate::compressor::encoder::Compressor;
use crate::compressor::error::EncodeError;
use crate::compressor::session::{Operation, Progress};

/// Exclusive stream state over the compressor's retained buffers and encoder.
pub(crate) struct SessionCore<'c, 'd> {
    compressor: &'c mut Compressor,
    dictionary: Option<&'d PreparedDictionary>,
    operation: OperationState,
}

/// Non-borrowing operation shared by raw guards and framed drivers.
#[derive(Debug)]
pub(crate) struct OperationState {
    state: StreamState,
}

impl<'c, 'd> SessionCore<'c, 'd> {
    /// The input one block holds (C's input block size).
    pub(crate) const fn block_limit(&self) -> usize {
        self.operation.state.block_limit()
    }

    /// Sets whether a Process call that fills a block at the end of its input
    /// encodes it at once (krapfli-seed; see `StreamState::process`).
    pub(crate) const fn set_eager(&mut self, eager: bool) {
        self.operation.state.eager = eager;
    }

    /// Starts after stream validation and workspace acquisition have succeeded.
    pub(crate) fn new(
        compressor: &'c mut Compressor,
        dictionary: Option<&'d PreparedDictionary>,
        limit: usize,
    ) -> Self {
        Self {
            compressor,
            dictionary,
            operation: OperationState::new(limit),
        }
    }
    pub(crate) fn process(
        &mut self,
        input: &[u8],
        output: &mut [u8],
        operation: Operation,
    ) -> Result<Progress, EncodeError> {
        self.operation
            .process(self.compressor, self.dictionary, input, output, operation)
    }
}

impl OperationState {
    pub(crate) const fn new(limit: usize) -> Self {
        Self {
            state: StreamState::new(limit),
        }
    }

    /// Runs one call into an initialized slice.
    pub(crate) fn process(
        &mut self,
        compressor: &mut Compressor,
        dictionary: Option<&PreparedDictionary>,
        input: &[u8],
        output: &mut [u8],
        operation: Operation,
    ) -> Result<Progress, EncodeError> {
        self.run(
            compressor,
            dictionary,
            input,
            Destination::Slice(output),
            operation,
        )
    }

    /// Validates session state and logical positions, then runs the shared scheduler.
    fn run(
        &mut self,
        compressor: &mut Compressor,
        dictionary: Option<&PreparedDictionary>,
        input: &[u8],
        output: Destination<'_>,
        operation: Operation,
    ) -> Result<Progress, EncodeError> {
        if self.state.phase == Phase::Failed {
            return Err(EncodeError::InvalidState {
                attempted: "process a stream that has already failed",
            });
        }

        let Compressor {
            workspace,
            staging,
            pending,
            pending_end,
            served,
            ..
        } = &mut *compressor;
        let Some(encoder) = workspace.encoder() else {
            self.state.phase = Phase::Failed;
            return Err(EncodeError::InternalInvariant {
                detail: "a session outlived the encoder it was started with",
            });
        };
        let outcome = self.state.process(
            encoder,
            dictionary.map(PreparedDictionary::inner),
            Buffers {
                staging,
                pending,
                pending_end,
                served,
                allow_pending: true,
            },
            input,
            Output::new(output),
            operation,
        );
        let progress = match outcome {
            Ok(progress) => progress,
            Err(error) => return Err(EncodeError::from_core(error, 0)),
        };
        Ok(progress)
    }
}

impl OperationState {
    pub(crate) fn release(&self, compressor: &mut Compressor) {
        if self.state.phase != Phase::Finished {
            compressor.workspace.invalidate();
        }
        compressor.staging.clear();
        compressor.pending_end = 0;
        compressor.served = 0;
        compressor.active = false;
        compressor.finish_operation();
    }
}

impl Drop for SessionCore<'_, '_> {
    fn drop(&mut self) {
        self.operation.release(self.compressor);
    }
}

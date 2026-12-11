//! Types shared by all optimizers.

use std::fmt;

/// How much work the optimizers may spend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effort {
    /// Abstract effort level: 1 is cheap, 10 moderate, 100 extreme, 1000 research grade.
    /// Optimizers scale iteration counts and candidate limits from this value.
    pub level: u32,
    /// Seed for every randomized decision. Equal seeds give equal output.
    pub seed: u64,
}

impl Default for Effort {
    fn default() -> Self {
        Self { level: 10, seed: 0 }
    }
}

/// Exact serialized size of a meta-block before and after an optimizer ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    /// Exact bits before the optimizer ran.
    pub bits_before: u64,
    /// Exact bits after the optimizer ran. Never larger than `bits_before`.
    pub bits_after: u64,
}

/// Errors returned by the optimizers.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The core crate rejected a meta-block or stream.
    Core(krapfli::Error),
    /// The match finder failed.
    MatchFinder(krapfli_lz::Error),
    /// An allocation sized from the input failed.
    AllocationFailed,
    /// An internal invariant did not hold. This is a bug, reported instead of panicking.
    InvariantViolated(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Core(e) => write!(f, "core error: {e}"),
            Self::MatchFinder(e) => write!(f, "match finder error: {e}"),
            Self::AllocationFailed => f.write_str("allocation failed"),
            Self::InvariantViolated(what) => write!(f, "internal invariant violated: {what}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<krapfli::Error> for Error {
    fn from(e: krapfli::Error) -> Self {
        Self::Core(e)
    }
}

impl From<krapfli_lz::Error> for Error {
    fn from(e: krapfli_lz::Error) -> Self {
        Self::MatchFinder(e)
    }
}

// SPDX-License-Identifier: MIT
//! Safe wrapper around the original, unmodified Google Brotli C encoder.
//!
//! This crate is the only place in the krapfli project that contains C code,
//! FFI, or `unsafe`. It exists solely so tests and benchmarks can obtain the
//! baseline encoding produced by Google's reference encoder (v1.2.1, vendored
//! under `vendor/brotli`). The Brotli decoder is deliberately neither vendored
//! nor compiled.
//!
//! Large-window mode (a non-standard extension) is never enabled, so every
//! stream produced here is plain RFC 7932.
//!
//! ```
//! use krapfli_cref::{compress, Params};
//!
//! let out = compress(b"hello hello hello hello", &Params::default())?;
//! assert!(!out.is_empty());
//! # Ok::<(), krapfli_cref::Error>(())
//! ```

use core::num::NonZeroUsize;
use std::fmt;

mod checked;
#[expect(
    unsafe_code,
    reason = "the single, minimal FFI boundary to the vendored Brotli C encoder"
)]
mod ffi;

/// Smallest accepted `lgwin` (log2 of the sliding window size).
pub const MIN_LGWIN: u8 = 10;
/// Largest accepted `lgwin` (large-window mode is never enabled).
pub const MAX_LGWIN: u8 = 24;
/// Largest accepted quality.
pub const MAX_QUALITY: u8 = 11;
/// Smallest nonzero `lgblock`.
pub const MIN_LGBLOCK: u8 = 16;
/// Largest accepted `lgblock`.
pub const MAX_LGBLOCK: u8 = 24;
/// Largest accepted `npostfix`.
pub const MAX_NPOSTFIX: u8 = 3;

/// Errors returned by this crate.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// `quality` was outside `0..=11`.
    InvalidQuality(u8),
    /// `lgwin` was outside `10..=24`.
    InvalidLgwin(u8),
    /// `lgblock` was neither `0` nor within `16..=24`.
    InvalidLgblock(u8),
    /// `size_hint` does not fit in the 32 bits the C API accepts.
    InvalidSizeHint(u64),
    /// `npostfix` was outside `0..=3`.
    InvalidNpostfix(u8),
    /// `ndirect` is not a multiple of `1 << npostfix` that is at most
    /// `15 << npostfix`.
    InvalidNdirect {
        /// The rejected `ndirect` value.
        ndirect: u32,
        /// The effective `npostfix` it was checked against.
        npostfix: u8,
    },
    /// `BrotliEncoderCreateInstance` returned null (out of memory).
    CreateFailed,
    /// `BrotliEncoderSetParameter` rejected the named parameter.
    SetParameterFailed(&'static str),
    /// `BrotliEncoderCompressStream` reported failure.
    CompressFailed,
    /// The encoder made no progress, so the loop was aborted instead of spinning.
    Stalled,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidQuality(q) => write!(f, "quality {q} is outside 0..=11"),
            Self::InvalidLgwin(w) => write!(f, "lgwin {w} is outside 10..=24"),
            Self::InvalidLgblock(b) => write!(f, "lgblock {b} is neither 0 nor in 16..=24"),
            Self::InvalidSizeHint(h) => write!(f, "size_hint {h} does not fit in 32 bits"),
            Self::InvalidNpostfix(p) => write!(f, "npostfix {p} is outside 0..=3"),
            Self::InvalidNdirect { ndirect, npostfix } => write!(
                f,
                "ndirect {ndirect} is not a multiple of 1<<{npostfix} up to 15<<{npostfix}"
            ),
            Self::CreateFailed => f.write_str("BrotliEncoderCreateInstance failed"),
            Self::SetParameterFailed(name) => {
                write!(f, "BrotliEncoderSetParameter rejected {name}")
            }
            Self::CompressFailed => f.write_str("BrotliEncoderCompressStream failed"),
            Self::Stalled => f.write_str("encoder made no progress"),
        }
    }
}

impl std::error::Error for Error {}

/// Compression mode hint (`BROTLI_PARAM_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// No assumptions about the input (the default).
    #[default]
    Generic,
    /// The input is UTF-8 text.
    Text,
    /// The input is a WOFF 2.0 font.
    Font,
}

impl Mode {
    /// The numeric value of the corresponding `BrotliEncoderMode`.
    const fn code(self) -> u32 {
        match self {
            Self::Generic => 0,
            Self::Text => 1,
            Self::Font => 2,
        }
    }
}

/// Encoder parameters. Illegal values are rejected by [`Params::validate`]
/// (which [`compress`] calls) and are never passed to C.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    /// Quality, `0..=11`. Default 11.
    pub quality: u8,
    /// log2 of the sliding window size, `10..=24`. Default 22.
    pub lgwin: u8,
    /// log2 of the input block size: `0` (encoder chooses) or `16..=24`.
    pub lgblock: u8,
    /// Mode hint. Default [`Mode::Generic`].
    pub mode: Mode,
    /// Expected total input size in bytes, if known; must fit in `u32`.
    pub size_hint: Option<u64>,
    /// Disable literal context modeling.
    pub disable_literal_context_modeling: bool,
    /// Number of distance postfix bits, `0..=3`; `None` lets the encoder choose.
    pub npostfix: Option<u8>,
    /// Number of direct distance codes; `None` lets the encoder choose.
    /// Must be a multiple of `1 << npostfix` and at most `15 << npostfix`
    /// (with `npostfix` taken as 0 when unset).
    pub ndirect: Option<u32>,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            quality: 11,
            lgwin: 22,
            lgblock: 0,
            mode: Mode::Generic,
            size_hint: None,
            disable_literal_context_modeling: false,
            npostfix: None,
            ndirect: None,
        }
    }
}

impl Params {
    /// Creates validated parameters with the given quality and window size and
    /// every other field at its default.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`] if `quality` or `lgwin` is out of range.
    pub fn new(quality: u8, lgwin: u8) -> Result<Self, Error> {
        let params = Self {
            quality,
            lgwin,
            ..Self::default()
        };
        params.validate()?;
        Ok(params)
    }

    /// Checks every field against the ranges the C encoder documents.
    ///
    /// # Errors
    ///
    /// Returns the first violated constraint as an [`Error`].
    pub fn validate(&self) -> Result<(), Error> {
        if self.quality > MAX_QUALITY {
            return Err(Error::InvalidQuality(self.quality));
        }
        if !(MIN_LGWIN..=MAX_LGWIN).contains(&self.lgwin) {
            return Err(Error::InvalidLgwin(self.lgwin));
        }
        if self.lgblock != 0 && !(MIN_LGBLOCK..=MAX_LGBLOCK).contains(&self.lgblock) {
            return Err(Error::InvalidLgblock(self.lgblock));
        }
        if let Some(hint) = self.size_hint
            && u32::try_from(hint).is_err()
        {
            return Err(Error::InvalidSizeHint(hint));
        }
        if let Some(p) = self.npostfix
            && p > MAX_NPOSTFIX
        {
            return Err(Error::InvalidNpostfix(p));
        }
        if let Some(ndirect) = self.ndirect {
            let npostfix = self.npostfix.unwrap_or(0);
            let (step, max) = match npostfix {
                0 => (1u32, 15u32),
                1 => (2, 30),
                2 => (4, 60),
                _ => (8, 120),
            };
            if ndirect > max || ndirect.checked_rem(step) != Some(0) {
                return Err(Error::InvalidNdirect { ndirect, npostfix });
            }
        }
        Ok(())
    }
}

/// Input is fed to the encoder in chunks of this size, exactly like the
/// reference `brotli` command-line tool (512 KiB). At qualities 0 and 1 the
/// encoder cuts blocks at call boundaries, so the chunk size is part of what
/// makes the output byte-identical to the CLI's.
const INPUT_CHUNK: NonZeroUsize = match NonZeroUsize::new(1 << 19) {
    Some(n) => n,
    None => NonZeroUsize::MIN,
};

/// Returns the version of the vendored Brotli encoder as `(major, minor, patch)`.
///
/// The C library packs it as `major << 24 | minor << 12 | patch`. A patch
/// number above 255 (which upstream has never used) saturates to 255.
#[must_use]
pub fn version() -> (u8, u8, u8) {
    let v = ffi::version();
    let part = |shifted: u32| u8::try_from(shifted).unwrap_or(u8::MAX);
    (part(v >> 24), part((v >> 12) & 0xFFF), part(v & 0xFFF))
}

/// Compresses `input` into a single Brotli stream with the reference C encoder.
///
/// Input is streamed in 512 KiB chunks, matching the reference CLI, so the output
/// is byte-identical to `brotli -q Q --lgwin=W -c FILE`. Inputs of any size are supported (the streaming API is used, so inputs
/// above 16 MiB become multiple meta-blocks).
///
/// # Errors
///
/// Returns an [`Error`] if `params` is invalid or the C encoder reports a
/// failure. Parameters are validated before any C code is called.
pub fn compress(input: &[u8], params: &Params) -> Result<Vec<u8>, Error> {
    params.validate()?;
    let mut enc = ffi::Encoder::new()?;
    enc.set_parameter(ffi::Param::Quality, u32::from(params.quality), "quality")?;
    enc.set_parameter(ffi::Param::Lgwin, u32::from(params.lgwin), "lgwin")?;
    enc.set_parameter(ffi::Param::Mode, params.mode.code(), "mode")?;
    if params.lgblock != 0 {
        enc.set_parameter(ffi::Param::Lgblock, u32::from(params.lgblock), "lgblock")?;
    }
    if params.disable_literal_context_modeling {
        enc.set_parameter(ffi::Param::DisableLiteralContextModeling, 1, "disable_lcm")?;
    }
    if let Some(hint) = params.size_hint {
        let hint = u32::try_from(hint).map_err(|_| Error::InvalidSizeHint(hint))?;
        enc.set_parameter(ffi::Param::SizeHint, hint, "size_hint")?;
    }
    if let Some(p) = params.npostfix {
        enc.set_parameter(ffi::Param::Npostfix, u32::from(p), "npostfix")?;
    }
    if let Some(n) = params.ndirect {
        enc.set_parameter(ffi::Param::Ndirect, n, "ndirect")?;
    }

    let bound = ffi::max_compressed_size(input.len());
    let guess = input.len().checked_div(2).unwrap_or(0).saturating_add(1024);
    let mut out = checked::with_capacity(if bound == 0 { guess } else { bound.min(guess) });

    for chunk in checked::chunks(input, INPUT_CHUNK) {
        let mut remaining = chunk;
        while !remaining.is_empty() {
            let before = remaining.len();
            enc.compress_stream(ffi::Operation::Process, &mut remaining)?;
            let drained = enc.drain(&mut out);
            if remaining.len() == before && drained == 0 {
                return Err(Error::Stalled);
            }
        }
    }
    let mut remaining: &[u8] = &[];
    loop {
        enc.compress_stream(ffi::Operation::Finish, &mut remaining)?;
        let drained = enc.drain(&mut out);
        if enc.is_finished() && !enc.has_more_output() {
            return Ok(out);
        }
        if drained == 0 {
            return Err(Error::Stalled);
        }
    }
}

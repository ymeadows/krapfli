// SPDX-License-Identifier: MIT
//! Adopted safe Rust Brotli encoder for krapfli's seed streams.
//!
//! Derived from mbrotli 0.5.23 (itself a port of the Google Brotli reference
//! encoder); see `PROVENANCE.md`.
#![forbid(unsafe_code)]
// Library code reaches integer and float conversions only through the audited helpers in
// `cast.rs` and `compressor/core/hq/cast.rs`. Test modules keep plain casts.
#![cfg_attr(
    test,
    allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        clippy::cast_possible_wrap,
        reason = "test code may use plain casts on values it controls"
    )
)]

#[macro_use]
extern crate alloc;

#[cfg(test)]
extern crate std;

mod api;
mod backend;
pub(crate) mod cast;
mod checked;
mod compressor;
#[allow(
    dead_code,
    reason = "helpers are adopted file by file while the indexing lint is being enforced"
)]
pub(crate) mod ix;
mod shared;
mod simd;
mod window;

pub use api::{
    Error, MAX_LGBLOCK, MAX_LGWIN, MAX_NPOSTFIX, MAX_QUALITY, MIN_LGBLOCK, MIN_LGWIN, MIN_QUALITY,
    Mode, Params, REFERENCE_VERSION, VERSION, compress,
};
use backend::Backend;
use window::{ConfigError, Window, WindowEncoding};

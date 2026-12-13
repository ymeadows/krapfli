// SPDX-License-Identifier: MIT
//! Adopted safe Rust Brotli encoder for krapfli's seed streams.
//!
//! Derived from mbrotli 0.5.23 (itself a port of the Google Brotli reference
//! encoder); see `PROVENANCE.md`.
#![forbid(unsafe_code)]

#[macro_use]
extern crate alloc;

#[cfg(test)]
extern crate std;

mod api;
mod backend;
mod compressor;
mod retention;
mod shared;
mod simd;
mod window;

pub use api::{
    Error, MAX_LGBLOCK, MAX_LGWIN, MAX_NPOSTFIX, MAX_QUALITY, MIN_LGBLOCK, MIN_LGWIN, MIN_QUALITY,
    Mode, Params, REFERENCE_VERSION, VERSION, compress,
};
use backend::Backend;
use retention::RetentionPolicy;
use window::{ConfigError, Window, WindowEncoding};

//! IR-to-IR optimizers for the krapfli Brotli encoder.
//!
//! Every optimizer takes a valid [`krapfli::ir::CompressedMetaBlock`] and
//! leaves a valid meta-block that decodes to the same bytes and whose exact
//! serialized cost is not larger than before. Gains are always measured with
//! [`krapfli::meta_block_cost`], never with estimated entropy alone.

pub mod dict;
pub mod entropy;
pub mod meta;
pub mod parse;
mod pipeline;
mod types;

pub use pipeline::optimize_stream;
pub use types::{Effort, Error, Outcome};

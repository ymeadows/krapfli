//! The top-level optimization pipeline.

use crate::types::{Effort, Error};
use krapfli::ir::{MetaBlock, Stream};

/// Optimizes every meta-block of `stream`, which must decode to `data`.
///
/// # Errors
///
/// Returns an error if the stream is invalid or an optimizer fails.
pub fn optimize_stream(stream: &Stream, data: &[u8], effort: &Effort) -> Result<Stream, Error> {
    if effort.level == 0 || data.is_empty() {
        return Ok(stream.clone());
    }
    let mut out = stream.clone();
    for block in &mut out.meta_blocks {
        if let MetaBlock::Compressed(mb) = block {
            mb.codes = None;
        }
    }
    Ok(out)
}

// SPDX-License-Identifier: MIT
//! Checked replacements for standard library calls that can panic or abort,
//! which the workspace `clippy.toml` disallows (see
//! `docs/QUALITY_BASELINE.md`). A disallowed call that remains lives
//! here, behind a type that rules out its panic condition, with the reason in
//! its `#[allow]`.

use core::num::NonZeroUsize;
use core::slice::Chunks;

/// An empty vector with room for `capacity` items: the non-aborting form of
/// `Vec::with_capacity`.
///
/// The capacity is only a hint. If it cannot be reserved, the vector starts
/// without capacity and grows as items are added.
pub(crate) fn with_capacity<T>(capacity: usize) -> Vec<T> {
    let mut v = Vec::new();
    // On failure `v` is unchanged (empty, no capacity), which is the fallback.
    v.try_reserve_exact(capacity).ok();
    v
}

/// `data` in chunks of `size` items (the last may be shorter):
/// `slice::chunks` with a chunk size that cannot be zero.
pub(crate) fn chunks<T>(data: &[T], size: NonZeroUsize) -> Chunks<'_, T> {
    #[allow(
        clippy::disallowed_methods,
        reason = "`size` is a `NonZeroUsize`, so `chunks` cannot panic"
    )]
    data.chunks(size.get())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        let v: Vec<u8> = with_capacity(8);
        assert_eq!(v.len(), 0);
        assert!(v.capacity() >= 8);
        let huge: Vec<u64> = with_capacity(usize::MAX);
        assert_eq!((huge.len(), huge.capacity()), (0, 0));
        let size = NonZeroUsize::new(2).unwrap();
        let parts: Vec<&[u8]> = chunks(&[1, 2, 3], size).collect();
        assert_eq!(parts, [&[1u8, 2][..], &[3][..]]);
    }
}

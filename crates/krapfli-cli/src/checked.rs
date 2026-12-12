//! Checked replacements for standard library calls that can panic or abort,
//! which the workspace `clippy.toml` disallows (see
//! `docs/clippy-disallowed.patch`). Allocation helpers report failure as
//! `None`; a disallowed call that remains lives here, behind a type that
//! rules out its panic condition, with the reason in its `#[allow]`.

use core::num::NonZeroUsize;
use core::slice::Chunks;

/// `len` copies of `value`: the fallible form of `vec![value; len]`.
///
/// Returns `None` if the allocation fails (including capacity overflow).
pub(crate) fn filled<T: Clone>(len: usize, value: T) -> Option<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).ok()?;
    v.resize(len, value);
    Some(v)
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
        assert_eq!(filled(2, 'x'), Some(Vec::from(['x', 'x'])));
        assert_eq!(filled(usize::MAX, 0u64), None);
        let size = NonZeroUsize::new(2).unwrap();
        let parts: Vec<&[u8]> = chunks(&[1, 2, 3], size).collect();
        assert_eq!(parts, [&[1u8, 2][..], &[3][..]]);
    }
}

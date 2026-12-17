// SPDX-License-Identifier: MIT
//! Exact match-length scan, with a portable SIMD tail.
//!
//! The reference encoder compares eight bytes at a time with an XOR and a
//! trailing-zero count (`c/enc/find_match_length.h`). That is already very fast
//! for the short matches the fast qualities mostly find, so this port keeps a
//! scalar prefix and only widens to native SIMD vectors once a match has
//! already run past [`SCALAR_PREFIX_BYTES`]. The result is the exact same
//! length in every case, so the emitted bitstream never depends on the level.

use crate::ix;
use crate::simd::{Simd, u8x16};

/// Bytes compared with scalar 64-bit loads before the SIMD loop is entered.
///
/// Short matches dominate quality 0 and 1, and entering a vector loop for them
/// costs more than it saves.
pub(crate) const SCALAR_PREFIX_BYTES: usize = 16;

/// Compares two equal-length windows eight bytes at a time.
///
/// Returns the number of leading equal bytes, or the length of the whole-word
/// prefix when every word matched. Iterating over fixed-size chunks keeps the
/// loop free of bounds checks without any unsafe code.
#[inline]
fn match_len_words(left: &[u8], right: &[u8]) -> usize {
    let (left_words, _) = left.as_chunks::<8>();
    let (right_words, _) = right.as_chunks::<8>();
    let mut matched = 0usize;
    for (left_word, right_word) in left_words.iter().zip(right_words) {
        let difference = u64::from_le_bytes(*left_word) ^ u64::from_le_bytes(*right_word);
        if difference != 0 {
            return matched
                .saturating_add(crate::cast::u32_to_usize(difference.trailing_zeros()) >> 3);
        }
        matched = matched.saturating_add(8);
    }
    matched
}

/// Defines a vector comparison loop for one concrete vector width.
///
/// `as_chunks` hands the loop `&[u8; LANES]` references, which are exactly the
/// array type the vector loads from, so `load_array_ref` takes them by
/// reference with neither a copy, a bounds check, nor a length assertion.
macro_rules! vector_scan {
    ($name:ident, $vector:ident, $lanes:literal) => {
        #[doc = concat!(
                            "Compares two windows ", stringify!($lanes), " bytes at a time.\n\n",
                            "Returns the number of leading equal bytes, or the length of the \
             whole-vector prefix when every vector matched."
                        )]
        #[inline]
        fn $name<S: Simd>(simd: S, left: &[u8], right: &[u8]) -> usize {
            let (left_vectors, _) = left.as_chunks::<$lanes>();
            let (right_vectors, _) = right.as_chunks::<$lanes>();
            let mut matched = 0usize;
            for (left_lanes, right_lanes) in left_vectors.iter().zip(right_vectors) {
                let equal = $vector::<S>::load_array_ref(simd, left_lanes)
                    .simd_eq($vector::<S>::load_array_ref(simd, right_lanes));
                if equal.any_false() {
                    return matched
                        .saturating_add(crate::cast::u32_to_usize(equal.to_bitmask().trailing_ones()));
                }
                matched = matched.saturating_add($lanes);
            }
            matched
        }
    };
}

vector_scan!(match_len_vectors_16, u8x16, 16);

/// Bytes [`match_len_native_vectors`] advances per step.
///
/// mbrotli picked the backend's native lane count here (16, 32 or 64); the
/// scalar shim of krapfli-seed always takes 16-byte steps.
#[inline]
const fn native_vector_stride<S: Simd>() -> usize {
    16
}

/// Runs the vector scan in 16-byte steps.
#[inline]
fn match_len_native_vectors<S: Simd>(simd: S, left: &[u8], right: &[u8]) -> usize {
    match_len_vectors_16(simd, left, right)
}

/// Compares two windows byte by byte, stopping at the shorter one.
#[inline]
fn match_len_bytes(left: &[u8], right: &[u8]) -> usize {
    left.iter()
        .zip(right)
        .take_while(|(left_byte, right_byte)| left_byte == right_byte)
        .count()
}

/// Returns how many bytes of `data[left..]` and `data[right..]` agree.
///
/// The comparison stops after `limit` bytes; neither side is read beyond it.
/// A window that does not fit inside `data` yields zero rather than panicking.
#[expect(
    clippy::inline_always,
    reason = "measured: plain #[inline] on the match-length entry points costs about 2% more \
              instructions at quality 11 (target/work/r4)"
)]
#[inline(always)]
pub(crate) fn find_match_length<S: Simd>(
    simd: S,
    data: &[u8],
    left: usize,
    right: usize,
    limit: usize,
) -> usize {
    // Two plain comparisons bound both windows for the rest of the scan.
    let (Some(left_window), Some(right_window)) = (data.get(left..), data.get(right..)) else {
        return 0;
    };
    let (Some(left_window), Some(right_window)) =
        (left_window.get(..limit), right_window.get(..limit))
    else {
        return 0;
    };
    scan_windows(simd, left_window, right_window)
}

/// Returns how many leading bytes two windows share, at most `limit`.
///
/// Whole eight-byte words first, then single bytes — the scan the reference's
/// `FindMatchLengthWithLimit` makes — with the bounds established once so the
/// loops carry no checks. Scalar on purpose: its callers compare static
/// dictionary words of at most twenty-four bytes, where a vector loop would
/// not pay for its setup. [`common_prefix_len_simd`] is the wide variant.
#[expect(
    clippy::inline_always,
    reason = "measured: plain #[inline] on the match-length entry points costs about 2% more \
              instructions at quality 11 (target/work/r4)"
)]
#[inline(always)]
pub(crate) fn common_prefix_len(left: &[u8], right: &[u8], limit: usize) -> usize {
    let limit = limit.min(left.len()).min(right.len());
    let whole_words = limit & !7;
    let (left_words, left_tail) = ix::head(left, limit)
        .split_at_checked(whole_words)
        .unwrap_or_default();
    let (right_words, right_tail) = ix::head(right, limit)
        .split_at_checked(whole_words)
        .unwrap_or_default();
    let matched = match_len_words(left_words, right_words);
    if matched < whole_words {
        return matched;
    }
    matched.saturating_add(match_len_bytes(left_tail, right_tail))
}

/// Counts the leading equal bytes of two windows of the same length.
#[expect(
    clippy::inline_always,
    reason = "measured: plain #[inline] on the match-length entry points costs about 2% more \
              instructions at quality 11 (target/work/r4)"
)]
#[inline(always)]
fn scan_windows<S: Simd>(simd: S, left_window: &[u8], right_window: &[u8]) -> usize {
    let limit = left_window.len().min(right_window.len());
    let (left_window, right_window) = (ix::head(left_window, limit), ix::head(right_window, limit));

    // Cheap scalar prefix. Most matches the fast qualities find are short, and
    // entering a vector loop for them costs more than it saves.
    let prefix = limit.min(SCALAR_PREFIX_BYTES) & !7;
    let mut matched = match_len_words(
        ix::head(left_window, prefix),
        ix::head(right_window, prefix),
    );
    if matched < prefix {
        return matched;
    }

    // Native-width vectors over the bulk of a long match.
    let stride = native_vector_stride::<S>();
    let remaining = limit.saturating_sub(matched);
    let whole_vectors = remaining.saturating_sub(remaining.checked_rem(stride).unwrap_or(0));
    let vectored = match_len_native_vectors(
        simd,
        ix::tail(left_window, matched),
        ix::tail(right_window, matched),
    );
    matched = matched.saturating_add(vectored);
    if vectored < whole_vectors {
        return matched;
    }

    // Whole-word and single-byte tails.
    let whole_words = limit.saturating_sub(matched) & !7;
    let words_end = matched.saturating_add(whole_words);
    let tail = match_len_words(
        ix::sub(left_window, matched..words_end),
        ix::sub(right_window, matched..words_end),
    );
    matched = matched.saturating_add(tail);
    if tail < whole_words {
        return matched;
    }

    matched.saturating_add(match_len_bytes(
        ix::tail(left_window, matched),
        ix::tail(right_window, matched),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::simd::dispatch;

    /// The stride the caller reasons with has to be the one the scan takes.
    ///
    /// `find_match_length` decides "did every step match?" by comparing the
    /// scan's result against the window rounded down to a whole number of
    /// strides. A stride wider than the scan's own step would round the window
    /// up past what the scan can report and truncate a match that ran to the
    /// limit, so the two must agree for every backend.
    #[test]
    fn the_reported_stride_is_the_one_the_vector_scan_takes() {
        fn check<S: Simd>(simd: S) {
            let stride = native_vector_stride::<S>();
            assert!(matches!(stride, 1 | 16 | 32 | 64), "stride {stride}");
            let data = vec![0xCDu8; 4 * stride];
            let left = vec![0xCDu8; 4 * stride];
            assert_eq!(
                match_len_native_vectors(simd, &left, &data),
                4 * stride,
                "a fully matching window has to report every stride"
            );
            // One byte short of two strides: a scan stepping by `stride` sees
            // one whole step, and the caller's guard has to agree.
            let window = 2 * stride - 1;
            assert_eq!(
                match_len_native_vectors(simd, &left[..window], &data[..window]),
                window - window % stride
            );
        }
        for level in crate::backend::Backend::levels() {
            dispatch!(level, simd => check(simd));
        }
    }
}

// SPDX-License-Identifier: MIT
//! Safe writes into caller-provided uninitialized output.

use core::mem::MaybeUninit;

/// Initializes `destination` from `source`, which must have the same length.
///
/// `<[MaybeUninit<u8>]>::write_copy_of_slice` needs Rust 1.93; this loop keeps
/// the 1.89 MSRV and compiles to a `memcpy`. Unequal lengths copy the shorter
/// prefix, which no caller relies on.
#[inline]
pub(crate) fn copy_to_uninit(destination: &mut [MaybeUninit<u8>], source: &[u8]) {
    debug_assert_eq!(destination.len(), source.len());
    for (slot, &byte) in destination.iter_mut().zip(source) {
        slot.write(byte);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_copy_is_a_no_op() {
        copy_to_uninit(&mut [], &[]);
    }
}

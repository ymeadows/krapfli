// SPDX-License-Identifier: MIT
//! Fixed-size heap tables whose length is part of their type.
//!
//! A `Box<[T; N]>` indexed by a value the compiler can bound (a `u8`, or a key
//! masked below `N`) needs no bounds check, and unlike a `Vec` it cannot be
//! resized by accident. These helpers build such tables through a `Vec` so a
//! zero fill reaches the allocator as a zeroed allocation instead of a copy of
//! a stack array.

use alloc::boxed::Box;

/// Allocates a fixed-size table filled with `initial`.
#[inline(always)]
pub(crate) fn fixed_table<T: Copy, const N: usize>(initial: T) -> Box<[T; N]> {
    let Ok(table) = crate::checked::filled(initial, N)
        .into_boxed_slice()
        .try_into()
    else {
        unreachable!("table was created with exactly N entries");
    };
    table
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_fixed_tables_initialize_every_entry() {
        assert_eq!(*fixed_table::<u32, 4>(0), [0; 4]);
        assert_eq!(*fixed_table::<u32, 4>(7), [7; 4]);
        assert_eq!(*fixed_table::<u32, 0>(7), [0_u32; 0]);
    }
}

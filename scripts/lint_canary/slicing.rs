// SPDX-License-Identifier: MIT
// expect: clippy::indexing_slicing
pub fn f(x: &[u8], i: usize) -> &[u8] { &x[i..] }

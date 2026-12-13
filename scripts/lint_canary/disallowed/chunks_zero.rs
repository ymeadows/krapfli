// SPDX-License-Identifier: MIT
// expect: clippy::disallowed_methods
pub fn f(v: &[u8], n: usize) -> usize { v.chunks(n).count() }

// SPDX-License-Identifier: MIT
// expect: clippy::disallowed_methods
pub fn f(a: &[u8], k: usize) -> usize { a.split_at(k).0.len() }

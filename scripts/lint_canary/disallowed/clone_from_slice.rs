// SPDX-License-Identifier: MIT
// expect: clippy::disallowed_methods
pub fn f(a: &mut [u8], b: &[u8]) { a.clone_from_slice(b) }

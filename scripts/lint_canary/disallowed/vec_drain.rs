// SPDX-License-Identifier: MIT
// expect: clippy::disallowed_methods
pub fn f(v: &mut Vec<u8>, k: usize) { v.drain(k..).for_each(drop) }

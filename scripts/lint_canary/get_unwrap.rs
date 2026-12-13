// SPDX-License-Identifier: MIT
// expect: clippy::get_unwrap
pub fn f(v: &[u8]) -> u8 { *v.get(0).unwrap() }

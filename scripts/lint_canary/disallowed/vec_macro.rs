// SPDX-License-Identifier: MIT
// expect: clippy::disallowed_macros
pub fn f(n: usize) -> Vec<u8> { vec![0u8; n] }

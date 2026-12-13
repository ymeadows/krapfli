// SPDX-License-Identifier: MIT
// expect: clippy::unwrap_used
pub fn f(x: Option<u8>) -> u8 { x.unwrap() }

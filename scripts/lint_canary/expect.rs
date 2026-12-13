// SPDX-License-Identifier: MIT
// expect: clippy::expect_used
pub fn f(x: Option<u8>) -> u8 { x.expect("present") }

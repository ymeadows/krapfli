// SPDX-License-Identifier: MIT
// expect: clippy::string_slice
pub fn f(s: &str) -> &str { &s[1..] }

// SPDX-License-Identifier: MIT
// expect: clippy::disallowed_methods
pub fn f(b: &[u8]) -> &str { unsafe { core::str::from_utf8_unchecked(b) } }

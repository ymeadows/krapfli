// SPDX-License-Identifier: MIT
// expect: unsafe_code
pub fn f(v: &[u8]) -> u8 { unsafe { *v.get_unchecked(0) } }

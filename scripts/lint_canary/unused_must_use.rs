// SPDX-License-Identifier: MIT
// expect: unused_must_use
pub fn g() -> Result<u8, ()> { Ok(1) }
pub fn f() { g(); }

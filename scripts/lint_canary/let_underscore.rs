// SPDX-License-Identifier: MIT
// expect: clippy::let_underscore_must_use
pub fn g() -> Result<u8, ()> { Ok(1) }
pub fn f() { let _ = g(); }

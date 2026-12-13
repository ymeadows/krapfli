// SPDX-License-Identifier: MIT
// expect: clippy::mem_forget
pub fn f(v: Vec<u8>) { std::mem::forget(v) }

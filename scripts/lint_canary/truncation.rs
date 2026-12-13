// SPDX-License-Identifier: MIT
// expect: clippy::cast_possible_truncation
pub fn f(x: u64) -> u32 { u32::try_from(x).unwrap_or(0) + (x as u32) }

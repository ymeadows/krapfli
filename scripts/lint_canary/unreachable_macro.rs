// SPDX-License-Identifier: MIT
// expect: clippy::unreachable
pub fn f(x: u8) -> u8 { match x { 0 => 1, _ => unreachable!() } }

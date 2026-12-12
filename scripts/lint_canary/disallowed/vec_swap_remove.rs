// expect: clippy::disallowed_methods
pub fn f(v: &mut Vec<u8>, k: usize) -> u8 { v.swap_remove(k) }

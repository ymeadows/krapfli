// expect: clippy::disallowed_methods
pub fn f(v: &mut Vec<u8>, k: usize) { v.insert(k, 1) }

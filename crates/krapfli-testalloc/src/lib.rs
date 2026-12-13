// SPDX-License-Identifier: MIT
//! A counting global allocator for krapfli's memory regression tests.
//!
//! The workspace forbids `unsafe` code, and implementing
//! [`GlobalAlloc`] needs two `unsafe` methods, so the allocator lives in this
//! separate crate, which only ever appears as a dev-dependency. A test binary
//! installs it with
//!
//! ```ignore
//! #[global_allocator]
//! static ALLOC: krapfli_testalloc::Counting = krapfli_testalloc::Counting;
//! ```
//!
//! and then reads [`current`] and [`peak`]: the bytes of live heap
//! allocations made through the Rust allocator (C code that calls `malloc`
//! directly is not counted). The counters are process-wide, so a binary that
//! measures should run its measurements from one test.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// The system allocator, counting live bytes and their peak.
#[derive(Debug, Clone, Copy, Default)]
pub struct Counting;

/// Records `bytes` newly allocated.
fn grow(bytes: usize) {
    let before = CURRENT.fetch_add(bytes, Ordering::Relaxed);
    PEAK.fetch_max(before.saturating_add(bytes), Ordering::Relaxed);
}

/// Records `bytes` released.
fn shrink(bytes: usize) {
    CURRENT.fetch_sub(bytes, Ordering::Relaxed);
}

#[expect(
    unsafe_code,
    reason = "a global allocator must implement the unsafe GlobalAlloc trait"
)]
// SAFETY: every method forwards to `System` with the caller's arguments
// unchanged, so `System`'s guarantees carry over; the counters only observe
// the sizes and never touch the memory.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller upholds `GlobalAlloc::alloc`'s contract (a
        // nonzero-size `layout`), which is exactly what `System.alloc` needs.
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            grow(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller guarantees `ptr` came from this allocator (that
        // is, from `System`, as `alloc` and `realloc` forward there) with
        // this `layout`.
        unsafe { System.dealloc(ptr, layout) };
        shrink(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller guarantees `ptr` came from this allocator with
        // `layout` and that `new_size` is valid for its alignment, which is
        // what `System.realloc` needs.
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            shrink(layout.size());
            grow(new_size);
        }
        new
    }
}

/// Bytes currently allocated through [`Counting`].
#[must_use]
pub fn current() -> usize {
    CURRENT.load(Ordering::Relaxed)
}

/// Highest [`current`] since the start or the last [`reset_peak`].
#[must_use]
pub fn peak() -> usize {
    PEAK.load(Ordering::Relaxed)
}

/// Starts a new measurement: the peak becomes the current allocation.
pub fn reset_peak() {
    PEAK.store(current(), Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_follow_the_calls() {
        reset_peak();
        let base = current();
        grow(100);
        assert_eq!(current(), base.saturating_add(100));
        assert!(peak() >= base.saturating_add(100));
        shrink(100);
        assert_eq!(current(), base);
        reset_peak();
        assert_eq!(peak(), base);
    }
}

// SPDX-License-Identifier: MIT
//! Calls the C functions the way a C program would.
#![expect(unsafe_code, reason = "the functions under test take raw pointers")]

use krapfli_ffi::{krapfli_compress, krapfli_compress_bound, krapfli_decompress};
use std::ptr;

const OK: i32 = 0;
const BAD_ARGUMENT: i32 = 1;
const OUTPUT_TOO_SMALL: i32 = 2;
const INVALID_STREAM: i32 = 3;

fn compress(data: &[u8], capacity: usize, effort: u32, lgwin: u32, threads: u32) -> (i32, Vec<u8>) {
    let mut out: Vec<u8> = std::iter::repeat_n(0, capacity).collect();
    let mut size = capacity;
    // SAFETY: the pointers and sizes come from live, separate buffers.
    let status = unsafe {
        krapfli_compress(
            data.as_ptr(),
            data.len(),
            out.as_mut_ptr(),
            &raw mut size,
            effort,
            lgwin,
            threads,
        )
    };
    out.truncate(if status == OK { size } else { 0 });
    (status, out)
}

fn decompress(stream: &[u8], capacity: usize) -> (i32, Vec<u8>) {
    let mut out: Vec<u8> = std::iter::repeat_n(0, capacity).collect();
    let mut size = capacity;
    // SAFETY: the pointers and sizes come from live, separate buffers.
    let status = unsafe {
        krapfli_decompress(
            stream.as_ptr(),
            stream.len(),
            out.as_mut_ptr(),
            &raw mut size,
        )
    };
    out.truncate(if status == OK { size } else { 0 });
    (status, out)
}

fn text() -> Vec<u8> {
    include_bytes!("../../../CONTRIBUTING.md").to_vec()
}

/// Bytes with no structure for the encoder to find.
fn noise(len: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64;
    std::iter::repeat_with(|| {
        x ^= x.wrapping_shl(13);
        x ^= x.wrapping_shr(7);
        x ^= x.wrapping_shl(17);
        x.to_le_bytes()[3]
    })
    .take(len)
    .collect()
}

#[test]
#[cfg_attr(miri, ignore = "compression is too slow under Miri")]
fn round_trips_within_the_bound() {
    for data in [Vec::new(), b"a".to_vec(), text(), noise(100_000)] {
        let (status, stream) = compress(&data, krapfli_compress_bound(data.len()), 1, 24, 1);
        assert_eq!(status, OK, "{} bytes", data.len());
        assert_eq!(decompress(&stream, data.len().max(1)), (OK, data));
    }
}

#[test]
#[cfg_attr(miri, ignore = "compression is too slow under Miri")]
fn threads_do_not_change_the_output() {
    let data = text();
    let bound = krapfli_compress_bound(data.len());
    assert_eq!(
        compress(&data, bound, 5, 22, 1),
        compress(&data, bound, 5, 22, 4)
    );
}

#[test]
fn rejects_arguments_out_of_range() {
    for (effort, lgwin, threads) in [
        (0, 22, 1),
        (1001, 22, 1),
        (1, 9, 1),
        (1, 25, 1),
        (1, 300, 1),
        (1, 22, 0),
    ] {
        assert_eq!(
            compress(b"abc", 100, effort, lgwin, threads).0,
            BAD_ARGUMENT
        );
    }
}

#[test]
fn rejects_null_pointers() {
    let mut size = 10;
    let mut out = [0; 10];
    let one = [0];
    let call = |input: *const u8, len: usize, output: *mut u8, size: *mut usize| {
        // SAFETY: null pointers are checked before use, and the others are valid.
        unsafe { krapfli_decompress(input, len, output, size) }
    };
    let (output, no_output) = (out.as_mut_ptr(), ptr::null_mut());
    assert_eq!(call(ptr::null(), 1, output, &raw mut size), BAD_ARGUMENT);
    assert_eq!(
        call(one.as_ptr(), 1, no_output, &raw mut size),
        BAD_ARGUMENT
    );
    assert_eq!(call(ptr::null(), 0, output, ptr::null_mut()), BAD_ARGUMENT);
    // A null input is fine when it is empty, although no bytes are not a Brotli stream.
    assert_eq!(call(ptr::null(), 0, output, &raw mut size), INVALID_STREAM);
    assert_eq!(size, 10, "an error leaves the size alone");
}

#[test]
#[cfg_attr(miri, ignore = "compression is too slow under Miri")]
fn reports_small_buffers_and_bad_streams() {
    let data = text();
    assert_eq!(compress(&data, 10, 1, 22, 1).0, OUTPUT_TOO_SMALL);
    let (_, stream) = compress(&data, data.len(), 1, 22, 1);
    assert_eq!(
        decompress(&stream, data.len().saturating_sub(1)).0,
        OUTPUT_TOO_SMALL
    );
    let cut: Vec<u8> = stream.iter().copied().take(stream.len() / 2).collect();
    assert_eq!(decompress(&cut, data.len()).0, INVALID_STREAM);
}

#[test]
fn the_bound_does_not_overflow() {
    assert_eq!(krapfli_compress_bound(usize::MAX), 0);
    assert!(krapfli_compress_bound(0) > 0);
}

/// Both functions share the code that handles pointers, so under Miri this
/// test covers it for compression too.
#[test]
fn decompresses_a_known_stream() {
    // From `brotli -q 11`.
    let stream = [
        0x1f, 0x16, 0x00, 0xf8, 0xc5, 0x63, 0x6c, 0x5d, 0xfb, 0x3a, 0x4a, 0x0c, 0x09, 0x7d, 0xc2,
        0x01, 0xe5, 0x9c, 0x6a, 0x00,
    ];
    let data = b"krapfli krapfli krapfli".to_vec();
    assert_eq!(decompress(&stream, 23), (OK, data.clone()));
    assert_eq!(decompress(&stream, 100), (OK, data));
    assert_eq!(decompress(&stream, 22).0, OUTPUT_TOO_SMALL);
    assert_eq!(decompress(b"\xff\xff", 100).0, INVALID_STREAM);
}

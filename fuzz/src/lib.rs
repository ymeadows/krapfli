//! Shared helpers for krapfli fuzz targets.
#![allow(unsafe_code)]

unsafe extern "C" {
    fn krapfli_ref_decode(
        input: *const u8,
        in_len: usize,
        out: *mut u8,
        out_cap: usize,
        out_len: *mut usize,
        err_code: *mut i32,
    ) -> i32;
}

/// Result of the reference decoder.
#[derive(Debug, PartialEq, Eq)]
pub enum RefResult {
    /// Accepted with this output.
    Ok(Vec<u8>),
    /// Rejected with the upstream error code (1000 trailing, 1001 truncated).
    Err(i32),
    /// Output exceeded the cap.
    TooBig,
}

/// Decodes with the upstream C decoder, output capped at `cap` bytes.
pub fn ref_decode(input: &[u8], cap: usize) -> RefResult {
    let mut out = vec![0u8; cap];
    let mut out_len = 0usize;
    let mut err = 0i32;
    // SAFETY: pointers and lengths describe live buffers owned here.
    let r = unsafe {
        krapfli_ref_decode(
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            cap,
            &mut out_len,
            &mut err,
        )
    };
    match r {
        1 => {
            out.truncate(out_len);
            RefResult::Ok(out)
        }
        2 => RefResult::TooBig,
        _ => RefResult::Err(err),
    }
}

unsafe extern "C" {
    fn krapfli_ref_transform(len: i32, index: i32, idx: i32, dst: *mut u8) -> i32;
}

/// The reference decoder's transformed dictionary word.
pub fn ref_transform(len: u32, index: u32, idx: u32) -> Option<Vec<u8>> {
    let mut buf = [0u8; 128];
    // SAFETY: buf is larger than any transformed word (at most 24 + 2 * 7 bytes).
    let n = unsafe {
        krapfli_ref_transform(
            i32::try_from(len).ok()?,
            i32::try_from(index).ok()?,
            i32::try_from(idx).ok()?,
            buf.as_mut_ptr(),
        )
    };
    let n = usize::try_from(n).ok()?;
    Some(buf[..n].to_vec())
}

unsafe extern "C" {
    fn krapfli_ref_context(mode: i32, p1: i32, p2: i32) -> i32;
}

/// The reference literal context id.
pub fn ref_context(mode: u32, p1: u8, p2: u8) -> u8 {
    // SAFETY: pure function of its integer arguments.
    let c = unsafe { krapfli_ref_context(i32::try_from(mode).unwrap(), i32::from(p1), i32::from(p2)) };
    u8::try_from(c).unwrap()
}

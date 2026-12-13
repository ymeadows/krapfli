// SPDX-License-Identifier: MIT
//! The only module with `unsafe`: a thin RAII wrapper over the Brotli encoder.
//!
//! Every C return value is checked. No raw pointer leaves this module.

use std::ffi::{c_int, c_void};
use std::marker::{PhantomData, PhantomPinned};
use std::ptr::{self, NonNull};

use crate::Error;

/// Opaque `BrotliEncoderState`.
#[repr(C)]
struct State {
    _data: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

type AllocFn = Option<unsafe extern "C" fn(*mut c_void, usize) -> *mut c_void>;
type FreeFn = Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>;

// SAFETY: the declarations match the signatures in vendor/brotli/c/include/brotli/encode.h
// (enums are C `int`, `BROTLI_BOOL` is `int`). The two `safe fn` items take and return
// only plain integers and have no preconditions.
unsafe extern "C" {
    fn BrotliEncoderCreateInstance(alloc: AllocFn, free: FreeFn, opaque: *mut c_void)
    -> *mut State;
    fn BrotliEncoderDestroyInstance(state: *mut State);
    fn BrotliEncoderSetParameter(state: *mut State, param: c_int, value: u32) -> c_int;
    fn BrotliEncoderCompressStream(
        state: *mut State,
        op: c_int,
        available_in: *mut usize,
        next_in: *mut *const u8,
        available_out: *mut usize,
        next_out: *mut *mut u8,
        total_out: *mut usize,
    ) -> c_int;
    fn BrotliEncoderIsFinished(state: *mut State) -> c_int;
    fn BrotliEncoderHasMoreOutput(state: *mut State) -> c_int;
    fn BrotliEncoderTakeOutput(state: *mut State, size: *mut usize) -> *const u8;
    safe fn BrotliEncoderMaxCompressedSize(input_size: usize) -> usize;
    safe fn BrotliEncoderVersion() -> u32;
}

/// Encoder parameters this crate sets (subset of `BrotliEncoderParameter`).
#[derive(Clone, Copy)]
pub(crate) enum Param {
    Mode,
    Quality,
    Lgwin,
    Lgblock,
    DisableLiteralContextModeling,
    SizeHint,
    Npostfix,
    Ndirect,
}

impl Param {
    const fn code(self) -> c_int {
        match self {
            Self::Mode => 0,
            Self::Quality => 1,
            Self::Lgwin => 2,
            Self::Lgblock => 3,
            Self::DisableLiteralContextModeling => 4,
            Self::SizeHint => 5,
            // 6 is BROTLI_PARAM_LARGE_WINDOW, which is never enabled.
            Self::Npostfix => 7,
            Self::Ndirect => 8,
        }
    }
}

/// Stream operations this crate uses (subset of `BrotliEncoderOperation`).
#[derive(Clone, Copy)]
pub(crate) enum Operation {
    Process,
    Finish,
}

impl Operation {
    const fn code(self) -> c_int {
        match self {
            Self::Process => 0,
            Self::Finish => 2,
        }
    }
}

/// Owning handle to a `BrotliEncoderState`; destroyed on drop.
pub(crate) struct Encoder {
    raw: NonNull<State>,
}

impl Encoder {
    /// Creates an encoder with the default allocator.
    pub(crate) fn new() -> Result<Self, Error> {
        // SAFETY: null allocator callbacks and a null opaque pointer select the
        // library's default malloc/free, as documented in encode.h.
        let raw = unsafe { BrotliEncoderCreateInstance(None, None, ptr::null_mut()) };
        NonNull::new(raw)
            .map(|raw| Self { raw })
            .ok_or(Error::CreateFailed)
    }

    /// Sets one parameter; must be called before the first compress call.
    pub(crate) fn set_parameter(
        &mut self,
        param: Param,
        value: u32,
        name: &'static str,
    ) -> Result<(), Error> {
        // SAFETY: `self.raw` is a live state owned by `self`, and `&mut self`
        // guarantees exclusive access.
        let ok = unsafe { BrotliEncoderSetParameter(self.raw.as_ptr(), param.code(), value) };
        if ok == 0 {
            Err(Error::SetParameterFailed(name))
        } else {
            Ok(())
        }
    }

    /// Feeds `input` to the encoder, advancing the slice past consumed bytes.
    /// Output is left inside the encoder; fetch it with [`Self::drain`].
    pub(crate) fn compress_stream(
        &mut self,
        op: Operation,
        input: &mut &[u8],
    ) -> Result<(), Error> {
        let mut available_in = input.len();
        let mut next_in = input.as_ptr();
        // Zero available output makes the encoder keep its output internally.
        let mut available_out: usize = 0;
        let mut next_out: *mut u8 = ptr::null_mut();
        // SAFETY: `self.raw` is live and exclusively borrowed. `next_in` points to
        // `available_in` readable bytes borrowed from `input` for the whole call.
        // `available_out` is 0, so `next_out` is never written through. All
        // out-pointers refer to live locals; `total_out` may be null per encode.h.
        let ok = unsafe {
            BrotliEncoderCompressStream(
                self.raw.as_ptr(),
                op.code(),
                &raw mut available_in,
                &raw mut next_in,
                &raw mut available_out,
                &raw mut next_out,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(Error::CompressFailed);
        }
        let consumed = input
            .len()
            .checked_sub(available_in)
            .ok_or(Error::CompressFailed)?;
        *input = input.get(consumed..).ok_or(Error::CompressFailed)?;
        Ok(())
    }

    /// Whether the encoder holds output that has not been taken yet.
    pub(crate) fn has_more_output(&mut self) -> bool {
        // SAFETY: `self.raw` is live and exclusively borrowed.
        unsafe { BrotliEncoderHasMoreOutput(self.raw.as_ptr()) != 0 }
    }

    /// Whether the stream has been finished and fully produced.
    pub(crate) fn is_finished(&mut self) -> bool {
        // SAFETY: `self.raw` is live and exclusively borrowed.
        unsafe { BrotliEncoderIsFinished(self.raw.as_ptr()) != 0 }
    }

    /// Moves all pending encoder output into `out`; returns the byte count.
    pub(crate) fn drain(&mut self, out: &mut Vec<u8>) -> usize {
        let mut total: usize = 0;
        while self.has_more_output() {
            let mut size: usize = 0;
            // SAFETY: `self.raw` is live and exclusively borrowed; `size == 0`
            // asks for as many bytes as are available.
            let ptr = unsafe { BrotliEncoderTakeOutput(self.raw.as_ptr(), &raw mut size) };
            if ptr.is_null() || size == 0 {
                break;
            }
            // SAFETY: on success the library returns `size` readable bytes that
            // stay valid until the next call on this state; the bytes are copied
            // before any such call, and `&mut self` prevents concurrent use.
            let chunk = unsafe { std::slice::from_raw_parts(ptr, size) };
            out.extend_from_slice(chunk);
            total = total.saturating_add(size);
        }
        total
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: `self.raw` came from `BrotliEncoderCreateInstance`, has not been
        // destroyed, and is never used again after this call.
        unsafe { BrotliEncoderDestroyInstance(self.raw.as_ptr()) };
    }
}

/// Upper bound on the compressed size of `input_size` bytes, or 0 if too large.
pub(crate) fn max_compressed_size(input_size: usize) -> usize {
    BrotliEncoderMaxCompressedSize(input_size)
}

/// Packed version number (`major << 24 | minor << 12 | patch`).
pub(crate) fn version() -> u32 {
    BrotliEncoderVersion()
}

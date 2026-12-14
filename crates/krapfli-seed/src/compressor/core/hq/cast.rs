// SPDX-License-Identifier: MIT
//! Audited numeric conversions for the high-quality encoder.
//!
//! The encoder mirrors C code that converts freely between `size_t`,
//! `uint32_t`, `double`, and `float`. Instead of scattering `as` casts through
//! the port, every conversion that `From` cannot express goes through one of
//! these helpers, so each conversion kind has a single audited site. Each
//! helper returns exactly what the `as` cast it replaces returned.

// The widening helpers below rely on `usize` being 32 or 64 bits wide.
const _: () = assert!(usize::BITS >= 32 && usize::BITS <= 64);

/// `u32` to `usize`: lossless because `usize` has at least 32 bits.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    reason = "lossless: usize is at least 32 bits (asserted above)"
)]
pub(crate) const fn usize_from_u32(value: u32) -> usize {
    value as usize
}

/// `usize` to `u64`: lossless because `usize` has at most 64 bits.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    reason = "lossless: usize is at most 64 bits (asserted above)"
)]
pub(crate) const fn u64_from_usize(value: usize) -> u64 {
    value as u64
}

/// The low `usize::BITS` bits of `value`. Equal to `value as usize`, which
/// is lossless on 64-bit targets.
#[inline(always)]
pub(crate) fn usize_low_bits_of_u64(value: u64) -> usize {
    usize::try_from(value & u64_from_usize(usize::MAX)).unwrap_or(usize::MAX)
}

/// The low 32 bits of `value`. Equal to `value as u32`.
#[inline(always)]
pub(crate) fn u32_low_bits_of_u64(value: u64) -> u32 {
    u32::try_from(value & 0xFFFF_FFFF).unwrap_or(u32::MAX)
}

/// The low 32 bits of `value`, as C's implicit `size_t` to `uint32_t`
/// conversion keeps them. Equal to `value as u32`.
#[inline(always)]
pub(crate) const fn u32_low_bits(value: usize) -> u32 {
    // Little-endian bytes put the low 32 bits first; usize has at least four
    // bytes (asserted above).
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// The low 32 bits of `value` reinterpreted as two's complement. Equal to
/// `value as i32`.
#[inline(always)]
pub(crate) const fn i32_low_bits(value: usize) -> i32 {
    i32::from_le_bytes(u32_low_bits(value).to_le_bytes())
}

/// `value` reinterpreted as two's complement. Equal to `value as i32`.
#[inline(always)]
pub(crate) const fn i32_from_u32_bits(value: u32) -> i32 {
    i32::from_le_bytes(value.to_le_bytes())
}

/// `value` sign-extended and reinterpreted as unsigned, then cut to
/// `usize::BITS`. Equal to `value as usize`.
#[inline(always)]
pub(crate) fn usize_from_i32_bits(value: i32) -> usize {
    usize_low_bits_of_u64(u64::from_le_bytes(i64::from(value).to_le_bytes()))
}

/// The low 16 bits of `value`. Equal to `value as u16`.
#[inline(always)]
pub(crate) fn u16_low_bits(value: usize) -> u16 {
    u16::try_from(value & 0xFFFF).unwrap_or(u16::MAX)
}

/// The low 8 bits of `value`. Equal to `value as u8`.
#[inline(always)]
pub(crate) fn u8_low_bits(value: usize) -> u8 {
    u8::try_from(value & 0xFF).unwrap_or(u8::MAX)
}

/// `usize` to `f64`, rounding to nearest like C's `(double)size_t`.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "round-to-nearest, the same conversion the C reference performs"
)]
pub(crate) const fn f64_from_usize(value: usize) -> f64 {
    value as f64
}

/// `u32` to `f32`, rounding to nearest like C's `(float)uint32_t`.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    reason = "round-to-nearest, the same conversion the C reference performs"
)]
pub(crate) const fn f32_from_u32(value: u32) -> f32 {
    value as f32
}

/// `f64` to `f32`, rounding to nearest like C's `(float)double`.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "round-to-nearest, the same conversion the C reference performs"
)]
pub(crate) const fn f32_from_f64(value: f64) -> f32 {
    value as f32
}

/// `f64` to `usize`: truncates toward zero and saturates (NaN gives 0). The
/// encoder only converts finite, non-negative values that fit, where this
/// equals C's `(size_t)double`.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "saturating truncation toward zero; inputs are finite, non-negative, and in range"
)]
pub(crate) const fn usize_from_f64(value: f64) -> usize {
    value as usize
}

/// `f64` to `u64`: truncates toward zero and saturates (NaN gives 0,
/// infinity gives `u64::MAX`), the semantics of `as`.
#[inline(always)]
#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "saturating truncation toward zero, which the caller relies on for its infinite sentinel"
)]
pub(crate) const fn u64_from_f64(value: f64) -> u64 {
    value as u64
}

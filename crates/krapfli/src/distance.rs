//! Distance codes, distance parameters, and the distance cache (RFC 7932 section 4).

use crate::error::Error;

/// Number of short (cache-relative) distance codes.
pub const NUM_SHORT_CODES: u32 = 16;
/// Largest number of extra bits of a distance code (non-large-window).
pub const MAX_DISTANCE_BITS: u32 = 24;

/// The `NPOSTFIX` and `NDIRECT` meta-block parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct DistanceParams {
    /// Number of postfix bits, 0..=3.
    pub npostfix: u8,
    /// Number of direct distance codes: `(0..=15) << npostfix`.
    pub ndirect: u8,
}

impl DistanceParams {
    /// Builds parameters from the six header bits' fields, validating them.
    ///
    /// # Errors
    /// [`Error::InvalidIr`] if `npostfix > 3` or `ndirect` is not `(0..=15) << npostfix`.
    pub fn new(npostfix: u8, ndirect: u8) -> Result<Self, Error> {
        let p = Self { npostfix, ndirect };
        if p.is_valid() {
            Ok(p)
        } else {
            Err(Error::InvalidIr("distance parameters"))
        }
    }

    /// True when the parameters are representable in the stream.
    #[must_use]
    pub fn is_valid(self) -> bool {
        self.npostfix <= 3
            && u32::from(self.ndirect) & self.postfix_mask() == 0
            && self.ndirect_field() <= 15
    }

    /// The four-bit `NDIRECT >> NPOSTFIX` header field.
    #[must_use]
    pub fn ndirect_field(self) -> u8 {
        self.ndirect.wrapping_shr(u32::from(self.npostfix.min(3)))
    }

    /// Size of the distance alphabet: `16 + NDIRECT + 48 << NPOSTFIX`.
    #[must_use]
    pub fn alphabet_size(self) -> u32 {
        let tail = 48u32.wrapping_shl(u32::from(self.npostfix.min(3)));
        NUM_SHORT_CODES
            .saturating_add(u32::from(self.ndirect))
            .saturating_add(tail)
    }

    fn postfix_mask(self) -> u32 {
        1u32.wrapping_shl(u32::from(self.npostfix.min(3)))
            .wrapping_sub(1)
    }

    /// Decodes a non-short distance symbol: returns (number of extra bits, base).
    ///
    /// The distance is `base + (extra << NPOSTFIX)`.
    #[must_use]
    pub fn symbol_base(self, symbol: u32) -> Option<(u32, u32)> {
        let ndirect = u32::from(self.ndirect);
        let first_complex = NUM_SHORT_CODES.saturating_add(ndirect);
        if symbol < NUM_SHORT_CODES || symbol >= self.alphabet_size() {
            return None;
        }
        if symbol < first_complex {
            return Some((0, symbol.saturating_sub(15)));
        }
        let p = u32::from(self.npostfix.min(3));
        let xcode = symbol.saturating_sub(first_complex);
        let ndistbits = 1u32.saturating_add(xcode.wrapping_shr(p.saturating_add(1)));
        let hcode = xcode.wrapping_shr(p);
        let lcode = xcode & self.postfix_mask();
        let offset = (2u32.saturating_add(hcode & 1))
            .checked_shl(ndistbits)?
            .checked_sub(4)?;
        let base = offset
            .checked_shl(p)?
            .checked_add(lcode)?
            .checked_add(ndirect)?
            .checked_add(1)?;
        Some((ndistbits, base))
    }

    /// Encodes an explicit distance: returns (symbol, number of extra bits, extra value).
    #[must_use]
    pub fn encode(self, distance: u32) -> Option<(u32, u32, u32)> {
        let ndirect = u32::from(self.ndirect);
        if distance == 0 {
            return None;
        }
        if distance <= ndirect {
            return Some((distance.saturating_add(15), 0, 0));
        }
        let p = u32::from(self.npostfix.min(3));
        let dist = 1u32
            .checked_shl(p.saturating_add(2))?
            .checked_add(distance.checked_sub(ndirect)?.checked_sub(1)?)?;
        let bucket = 31u32.checked_sub(dist.leading_zeros())?.checked_sub(1)?;
        let postfix = dist & self.postfix_mask();
        let prefix = dist.wrapping_shr(bucket) & 1;
        let offset = (2u32.saturating_add(prefix)).checked_shl(bucket)?;
        let nbits = bucket.checked_sub(p)?;
        if nbits == 0 || nbits > MAX_DISTANCE_BITS {
            return None;
        }
        let high = nbits
            .checked_sub(1)?
            .checked_mul(2)?
            .checked_add(prefix)?
            .checked_shl(p)?;
        let symbol = NUM_SHORT_CODES
            .checked_add(ndirect)?
            .checked_add(high)?
            .checked_add(postfix)?;
        let extra = dist.checked_sub(offset)?.wrapping_shr(p);
        if symbol >= self.alphabet_size() {
            return None;
        }
        Some((symbol, nbits, extra))
    }
}

/// The ring of the last four distances; index 0 is the most recent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DistanceCache(pub [u32; 4]);

impl Default for DistanceCache {
    fn default() -> Self {
        Self([4, 11, 15, 16])
    }
}

impl DistanceCache {
    /// Resolves short code `code` (0..=15); `None` if the result is not positive.
    #[must_use]
    pub fn resolve(&self, code: u8) -> Option<u32> {
        let [last, second, third, fourth] = self.0;
        let (base, delta): (u32, i32) = match code {
            0 => (last, 0),
            1 => (second, 0),
            2 => (third, 0),
            3 => (fourth, 0),
            4..=9 => (last, short_delta(code.saturating_sub(4))),
            10..=15 => (second, short_delta(code.saturating_sub(10))),
            _ => return None,
        };
        let value = base.checked_add_signed(delta)?;
        (value > 0).then_some(value)
    }

    /// Pushes a newly used distance.
    pub fn push(&mut self, distance: u32) {
        let [a, b, c, _] = self.0;
        self.0 = [distance, a, b, c];
    }
}

/// Offsets -1, +1, -2, +2, -3, +3 for short codes 4..=9 and 10..=15.
const fn short_delta(index: u8) -> i32 {
    match index {
        0 => -1,
        1 => 1,
        2 => -2,
        3 => 2,
        4 => -3,
        _ => 3,
    }
}

#[cfg(test)]
#[allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::cast_possible_truncation
)]
mod tests {
    use super::*;

    fn all_params() -> Vec<DistanceParams> {
        let mut v = Vec::new();
        for npostfix in 0..=3u8 {
            for field in 0..=15u8 {
                v.push(DistanceParams::new(npostfix, field << npostfix).unwrap());
            }
        }
        v
    }

    #[test]
    fn validity() {
        assert!(DistanceParams::new(4, 0).is_err());
        assert!(DistanceParams::new(1, 3).is_err());
        assert!(DistanceParams::new(0, 16).is_err());
        assert!(DistanceParams::new(3, 120).is_ok());
        assert_eq!(DistanceParams::new(3, 120).unwrap().ndirect_field(), 15);
        assert_eq!(DistanceParams::default().alphabet_size(), 64);
        assert_eq!(
            DistanceParams::new(3, 120).unwrap().alphabet_size(),
            16 + 120 + 384
        );
    }

    #[test]
    fn encode_decode_round_trip() {
        for p in all_params() {
            let mut d = 1u32;
            while d < (1 << 26) {
                let (sym, nbits, extra) = p.encode(d).unwrap();
                let (bits, base) = p.symbol_base(sym).unwrap();
                assert_eq!(bits, nbits);
                assert!(extra < (1 << nbits) || nbits == 0);
                assert_eq!(base + (extra << p.npostfix), d, "{p:?} {d}");
                d += 1 + d / 7;
            }
            assert_eq!(p.encode(0), None);
            assert_eq!(p.symbol_base(15), None);
            assert_eq!(p.symbol_base(p.alphabet_size()), None);
        }
    }

    #[test]
    fn every_symbol_decodes() {
        for p in all_params() {
            for sym in 16..p.alphabet_size() {
                let (bits, base) = p.symbol_base(sym).unwrap();
                assert!(bits <= MAX_DISTANCE_BITS);
                let (s2, b2, e2) = p.encode(base).unwrap();
                assert_eq!((s2, b2, e2), (sym, bits, 0));
            }
        }
    }

    #[test]
    fn cache_codes() {
        let c = DistanceCache::default();
        let expect = [4, 11, 15, 16, 3, 5, 2, 6, 1, 7, 10, 12, 9, 13, 8, 14];
        for (code, want) in expect.iter().enumerate() {
            assert_eq!(c.resolve(code as u8), Some(*want));
        }
        assert_eq!(c.resolve(16), None);
        let mut small = DistanceCache([1, 2, 3, 4]);
        assert_eq!(small.resolve(4), None);
        assert_eq!(small.resolve(8), None);
        small.push(9);
        assert_eq!(small.0, [9, 1, 2, 3]);
    }

    #[test]
    fn encode_rejects_beyond_max_distance_bits() {
        for p in all_params() {
            // The largest encodable distance uses exactly MAX_DISTANCE_BITS extra bits.
            let last = p.alphabet_size() - 1;
            let (bits, base) = p.symbol_base(last).unwrap();
            assert_eq!(bits, MAX_DISTANCE_BITS);
            let top = base + (((1u32 << bits) - 1) << p.npostfix);
            let (sym, nbits, extra) = p.encode(top).unwrap();
            assert_eq!(
                (sym, nbits, extra),
                (last, MAX_DISTANCE_BITS, (1 << bits) - 1)
            );
            // One 25-bit bucket higher is out of range, as is anything near u32::MAX.
            assert_eq!(p.encode(top + (1 << p.npostfix)), None, "{p:?}");
            assert_eq!(p.encode(top.saturating_mul(2)), None);
            assert_eq!(p.encode(u32::MAX - 3), None);
            assert_eq!(p.encode(u32::MAX), None);
        }
    }
}

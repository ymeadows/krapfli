//! Length codes, command symbols, and small helpers shared by the parser.

use krapfli::dictionary;
use krapfli::distance::DistanceCache;
use krapfli::tables::{COPY_LENGTH, CodeRange, CommandCode, INSERT_LENGTH, join_command};
use krapfli::transform::{self, Transformed};

/// Number of insert (and copy) length codes.
pub(super) const NUM_LEN_CODES: usize = 24;

/// Index of the range of `table` containing `value` (the last range for larger values).
fn code_of(table: &[CodeRange], value: u32) -> usize {
    table.partition_point(|r| r.base <= value).saturating_sub(1)
}

/// Insert length code of `len`.
pub(super) fn insert_code(len: u32) -> usize {
    code_of(&INSERT_LENGTH, len)
}

/// Copy length code of `len` (`len >= 2`).
pub(super) fn copy_code(len: u32) -> usize {
    code_of(&COPY_LENGTH, len)
}

/// Number of extra bits of insert code `code`.
pub(super) fn insert_extra(code: usize) -> u32 {
    INSERT_LENGTH.get(code).map_or(0, |r| r.extra_bits)
}

/// Number of extra bits of copy code `code`.
pub(super) fn copy_extra(code: usize) -> u32 {
    COPY_LENGTH.get(code).map_or(0, |r| r.extra_bits)
}

/// Command symbol for an insert code, copy code, and distance flag.
pub(super) fn command_symbol(ins: usize, copy: usize, implicit: bool) -> Option<usize> {
    let code = CommandCode {
        insert_code: u32::try_from(ins).ok()?,
        copy_code: u32::try_from(copy).ok()?,
        implicit_distance: implicit,
    };
    join_command(code).and_then(|s| usize::try_from(s).ok())
}

/// Distance context (0..=3) of a copy length.
pub(super) fn distance_context(copy_len: u32) -> usize {
    krapfli::tables::distance_context(copy_len)
}

/// Resolves a short distance code against a cache.
pub(super) fn resolve(cache: [u32; 4], code: u8) -> Option<u32> {
    DistanceCache(cache).resolve(code)
}

/// The cache after a command with distance `distance` that pushes.
pub(super) fn pushed(cache: [u32; 4], distance: u32) -> [u32; 4] {
    let [a, b, c, _] = cache;
    [distance, a, b, c]
}

/// A small deterministic hash of a distance cache.
pub(super) fn cache_hash(cache: [u32; 4]) -> u32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in cache {
        h ^= u64::from(v);
        h = h.wrapping_mul(0x0100_0000_01b3);
        h ^= h >> 29;
    }
    let folded = (h >> 32) ^ (h & 0xFFFF_FFFF);
    u32::try_from(folded & 0xFFFF_FFFF).unwrap_or(0)
}

/// Splits a dictionary word offset into (word index, transform id) for a word length.
fn split_offset(word_len: u32, offset: u32) -> Option<(u32, u32)> {
    let bits = dictionary::size_bits(word_len)?;
    let mask = 1u32.checked_shl(bits)?.checked_sub(1)?;
    Some((offset & mask, offset.checked_shr(bits)?))
}

/// The bytes produced by a static dictionary reference, if it is valid.
pub(super) fn dictionary_bytes(word_len: u32, offset: u32) -> Option<Transformed> {
    let (index, id) = split_offset(word_len, offset)?;
    if id >= transform::NUM_TRANSFORMS {
        return None;
    }
    let word = dictionary::word(word_len, index)?;
    transform::apply(word, id)
}

/// Number of bytes produced by a static dictionary reference, if it is valid.
pub(super) fn dictionary_len(word_len: u32, offset: u32) -> Option<usize> {
    let (index, id) = split_offset(word_len, offset)?;
    dictionary::word(word_len, index)?;
    transform::transformed_len(usize::try_from(word_len).ok()?, id)
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_tables() {
        for len in 0..30_000u32 {
            let ins = insert_code(len);
            assert!(INSERT_LENGTH[ins].contains(len), "{len}");
        }
        for len in 2..30_000u32 {
            let c = copy_code(len);
            assert!(COPY_LENGTH[c].contains(len), "{len}");
        }
        assert_eq!(copy_code(1 << 24), 23);
        assert_eq!(insert_code(1 << 24), 23);
        assert_eq!(command_symbol(0, 0, true), Some(0));
        assert_eq!(command_symbol(8, 0, true), None);
    }

    #[test]
    fn dictionary_helpers() {
        assert_eq!(dictionary_bytes(4, 0).unwrap().bytes(), b"time");
        assert_eq!(dictionary_len(4, 1024), Some(5));
        assert!(dictionary_bytes(4, 121 << 10).is_none());
        assert!(dictionary_len(3, 0).is_none());
        assert_ne!(cache_hash([1, 2, 3, 4]), cache_hash([2, 1, 3, 4]));
        assert_eq!(pushed([1, 2, 3, 4], 9), [9, 1, 2, 3]);
        assert_eq!(resolve([4, 11, 15, 16], 4), Some(3));
    }
}

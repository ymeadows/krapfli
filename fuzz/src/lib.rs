// SPDX-License-Identifier: MIT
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
    let c =
        unsafe { krapfli_ref_context(i32::try_from(mode).unwrap(), i32::from(p1), i32::from(p2)) };
    u8::try_from(c).unwrap()
}

use krapfli::ir::{MetaBlock, Stream};
use krapfli::{CodeEffort, SerializeOptions};

/// Every serialization option combination worth exercising: all
/// `keep_codes`, `allow_uncompressed`, and `CodeEffort` values with
/// `refine_rounds` in {0, 2}, plus `SerializeOptions::strongest()`.
pub fn all_options() -> Vec<SerializeOptions> {
    let mut v = Vec::new();
    for keep_codes in [true, false] {
        for allow_uncompressed in [true, false] {
            for refine_rounds in [0u8, 2] {
                for code_effort in [CodeEffort::Fast, CodeEffort::Exact, CodeEffort::Search] {
                    v.push(SerializeOptions {
                        keep_codes,
                        allow_uncompressed,
                        refine_rounds,
                        code_effort,
                    });
                }
            }
        }
    }
    v.push(SerializeOptions::strongest());
    v
}

/// Asserts that `strongest()` output is never larger than default output.
/// Returns without checking if either serialization fails (callers check
/// serialize success separately).
pub fn assert_strongest_not_larger(stream: &Stream) {
    let d = krapfli::serialize_with(stream, &SerializeOptions::default());
    let s = krapfli::serialize_with(stream, &SerializeOptions::strongest());
    if let (Ok(d), Ok(s)) = (d, s) {
        assert!(
            s.len() <= d.len(),
            "strongest output {} bytes larger than default {}",
            s.len(),
            d.len()
        );
    }
}

/// Option subset for one input: two consecutive combinations (starting point derived from the
/// input bytes, rotating through the effort levels) plus `strongest()`, so the
/// whole matrix is covered across a corpus while the per-input cost stays
/// bounded (Search is far slower under sanitizers).
pub fn options_for(data: &[u8]) -> Vec<SerializeOptions> {
    let mut all = all_options();
    let strongest = all.pop().expect("strongest");
    let mut h: usize = 0xcbf2_9ce4;
    for &b in data.iter().take(256) {
        h = (h ^ usize::from(b)).wrapping_mul(0x0100_0193);
    }
    let n = all.len();
    let mut v: Vec<_> = (0..2).map(|i| all[(h % n + i) % n]).collect();
    v.push(strongest);
    v
}

/// True for about one input in `n`, chosen by a hash of the input bytes, so the expensive
/// checks run on a spread of the corpus rather than on every input. Different `salt` values
/// (0 to 4) draw from different hash bits, so the choices are independent of one another and
/// of the low hash bits that `quick_options_for` uses to pick option fields.
pub fn one_in(data: &[u8], n: usize, salt: u32) -> bool {
    let mixed = (hash(data) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    usize::try_from(mixed >> (24 + 8 * salt)).is_ok_and(|x| x % n == 0)
}

fn hash(data: &[u8]) -> usize {
    let mut h: usize = 0xcbf2_9ce4;
    for &b in data.iter().take(256) {
        h = (h ^ usize::from(b)).wrapping_mul(0x0100_0193);
    }
    h
}

/// Cheap option subset for targets that must run fast (hundreds of executions per second).
///
/// Always: the default `Fast` code effort with `keep_codes` false and no uncompressed
/// fallback (the options under which the targets adopt the written codes), and the same with
/// `keep_codes` true. For about half the inputs, rotating on the input hash: one `Fast` or
/// `Exact` combination of `keep_codes`, `allow_uncompressed`, and `refine_rounds` in {0, 1}. For
/// about one input in 8, `CodeEffort::Search` (the header-aware code search, one to two
/// orders of magnitude slower) with `refine_rounds` 2.
pub fn quick_options_for(data: &[u8]) -> Vec<SerializeOptions> {
    let h = hash(data);
    let mut v = vec![
        SerializeOptions {
            keep_codes: false,
            allow_uncompressed: false,
            refine_rounds: 0,
            code_effort: CodeEffort::Fast,
        },
        SerializeOptions {
            keep_codes: true,
            allow_uncompressed: false,
            refine_rounds: 1,
            code_effort: CodeEffort::Fast,
        },
    ];
    if one_in(data, 2, 4) {
        v.push(SerializeOptions {
            keep_codes: h & 1 == 0,
            allow_uncompressed: h & 2 == 0,
            refine_rounds: u8::from(h & 4 == 0),
            code_effort: if h & 8 == 0 {
                CodeEffort::Fast
            } else {
                CodeEffort::Exact
            },
        });
    }
    if one_in(data, 8, 0) {
        v.push(SerializeOptions {
            keep_codes: h & 16 == 0,
            allow_uncompressed: true,
            refine_rounds: 2,
            code_effort: CodeEffort::Search,
        });
    }
    v
}

/// Total context map entries (literal and distance) over the compressed meta-blocks.
pub fn map_entries(stream: &Stream) -> usize {
    stream
        .meta_blocks
        .iter()
        .map(|m| match m {
            MetaBlock::Compressed(c) => c.literal_context_map.len() + c.distance_context_map.len(),
            MetaBlock::Uncompressed(_) => 0,
        })
        .sum()
}

/// `CodeEffort::Search` runs a header-aware search over context maps and block type symbols.
/// Its cost grows with the number of block types and trees, not with the output size: a
/// 260-byte stream with 256 block types took 0.8 s per serialization under the fuzz build
/// (see docs/QUALITY_BASELINE.md). Search therefore runs only on streams with few block types
/// and a small output; `Fast` and `Exact` cover every shape.
pub fn search_affordable(stream: &Stream, out_len: usize) -> bool {
    out_len <= 1 << 16
        && stream.meta_blocks.iter().all(|m| match m {
            MetaBlock::Compressed(c) => {
                c.literal_split.num_types <= 16
                    && c.command_split.num_types <= 16
                    && c.distance_split.num_types <= 16
            }
            MetaBlock::Uncompressed(_) => true,
        })
}

/// The options a fast target serializes `stream` (decoding to `out_len` bytes) with:
/// [`quick_options_for`], without `Search` unless the stream is [`search_affordable`] and
/// the input hash selects one input in 4 of those (about one input in 32 overall), and with
/// only the two baseline option sets for streams with more than 2,048 context map entries
/// (map encoding is linear in the map size but costs milliseconds per 16,384 entries).
pub fn options_for_stream(data: &[u8], stream: &Stream, out_len: usize) -> Vec<SerializeOptions> {
    let mut v = quick_options_for(data);
    if map_entries(stream) > 2048 {
        v.truncate(2);
    }
    if !(search_affordable(stream, out_len) && one_in(data, 4, 1)) {
        v.retain(|o| o.code_effort != CodeEffort::Search);
    }
    v
}

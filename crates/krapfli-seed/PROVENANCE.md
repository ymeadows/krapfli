# Provenance of krapfli-seed

krapfli-seed is the quality 10 and 11 Brotli encoder that krapfli uses for its
seed streams. It is adopted code: almost all of it comes from mbrotli, a safe
Rust port of the Google Brotli reference encoder.

## Source

| Item | Value |
| --- | --- |
| Project | mbrotli, https://github.com/M-Compressors/mbrotli |
| Version | 0.5.23 |
| Commit | `f0ba888cc15fbbc234359fa713606072f10a6c30` (December 6, 2026) |
| License | MIT OR Apache-2.0; krapfli-seed takes it under **MIT** |
| Upstream of mbrotli | google/brotli. mbrotli's NOTICE names v1.2.0 (commit `028fb5a`); its README and CHANGELOG say it tracks `master` at `4508218e` (September 1, 2026), which still reports version 1.2.0 |
| Adopted on | December 13, 2026 |

Copyright notices kept (see `LICENSE-MIT` in this directory and
`THIRD_PARTY_NOTICES.md` at the repository root):

- "Copyright (c) 2026 mbrotli contributors" (mbrotli's MIT license).
- "Copyright (c) 2009, 2010, 2013-2016 by the Brotli Authors" (google/brotli,
  MIT), which mbrotli's NOTICE carries for the static dictionary, transform,
  prefix-code and context tables, and the encoder algorithms.

Every Rust file carries `// SPDX-License-Identifier: MIT`.

## What was kept

Only the quality 10 and 11 pipeline and what it needs: the H10 binary-tree
hasher, the Zopfli backward-reference search, the static dictionary matcher,
block splitting and clustering, entropy coding and the bit-stream writer, the
streaming session that feeds them, and their unit tests.

File mapping: each file under `src/` keeps the path it had under mbrotli's
`src/`, except the files marked new.

| krapfli-seed | mbrotli | Lines (kept / original) |
| --- | --- | --- |
| `src/api.rs` | new: the `compress` entry point, `Params` (mirroring `krapfli-cref`), and the driver that replays C's streaming calls | 373 / new |
| `src/simd.rs` | new: scalar stand-in for the `fearless_simd` vector types | 342 / new |
| `src/compressor/dictionary.rs` | new: empty stand-in for the prepared-dictionary type | 24 / new |
| `src/compressor/core/rfc9841/context.rs` | rewritten as an empty enum (no shared dictionaries) | 21 / 512 |
| `src/lib.rs` | rewritten (crate root and docs) | 28 / 664 |
| `src/backend.rs` | rewritten (one scalar backend) | 20 / 241 |
| `src/compressor/core/hq/*.rs` | same paths | 7,656 / 9,383 |
| `src/compressor/core/*.rs` and `rfc9841/{mod,window}.rs` | same paths | 1,332 / 2,626 |
| `src/compressor/*.rs` and `compressor/shared/mod.rs` | same paths | 1,818 / 4,066 |
| `src/shared/**/*.rs` | same paths | 7,538 / 10,818 |
| `src/retention.rs`, `src/window.rs` | same paths | 229 / 312 |
| `src/shared/dictionary/words.bin` | same path (the RFC 7932 dictionary, identical to `crates/krapfli/data/dictionary.bin`) | 122,784 bytes |
| `src/shared/dictionary/lut_buckets.bin`, `lut_words.bin` | same paths (static dictionary lookup tables) | 65,536 and 126,820 bytes |

In total 19,381 lines of Rust in `src/` (unit tests included), 739 of them in
the three new files, out of 78,112 in mbrotli's `src/`. About 58,700 lines
of mbrotli's `src/` were dropped.

## What was removed

- The decoder (`src/decompressor/`), the framing layer (`src/framing/`), the
  I/O adapters (`src/io.rs`, `src/parallel/`), `src/finish_error.rs`, the FFI
  crates, benches, fuzz targets and the `hotpath` profiling feature.
- Qualities 0 to 9: `compressor/core/fast/`, `compressor/core/greedy/`,
  `compressor/core/fragment.rs`, and their hashers.
- Shared and serialized dictionaries (RFC 9841): `src/dictionary/`,
  `compressor/dictionary/`, the `rfc9841` dictionary files,
  `shared/decode_dictionary.rs`, `shared/decode_serialized.rs`. Where kept code
  still names the dictionary types, they are empty enums, so those branches are
  statically unreachable (`match *context {}`).
- Every Cargo feature (`experimental`, `std`, `hotpath`, the SIMD level
  features): the code was resolved for the default configuration and the
  `cfg` branches of the other features were deleted.
- Unused binary tables (`hash_lengths.bin`, `hash_words.bin`,
  `builtin_prefix_suffix.bin`, `builtin_transforms.bin`) and test fixtures,
  and the doc-comment examples that used mbrotli's public API (the adopted
  items are crate-private here).
- The retention policy (`src/retention.rs`) and the `retained_bytes` and
  `release_parked` accounting behind it: krapfli-seed always uses mbrotli's
  default policy, which keeps the encoder, so trimming never ran. One
  `retained_bytes` (the literal cost arena's) stays for its unit test. Removed
  after the lint counts below were taken.
- Code that krapfli's one-shot calls cannot reach (December 13, 2026,
  found by coverage): flushing and byte padding (`Operation::Flush`,
  `flush_block`, `inject_byte_padding`), size-hint inference for streams
  (`SizeHint`, `infer_size_hint` and the stream parameter chain), encoder reuse
  (`reset_for`, `HqEncoder::reset`, `RingBuffer::reset`), the prefix dispatch
  of `create_references` and its `prefix_copy_length` and
  `extend_into_prefix`, large windows (`WindowBits::large`,
  `WindowEncoding::Large`, `EncoderConfig::validate`), `CompressorBuilder`,
  the vector and uninitialized output destinations (`shared/uninit.rs`),
  the `Vec` bit buffer, the I/O error conversions and the `IOError` and
  `Shared` error variants, `compressor/shared/mod.rs`, and the identity
  `logical_position` and no-op `finish_operation`. Line coverage of the crate
  went from 94.67% to 97.09% and function coverage from 95.34% to 99.77%.
- 173 unit tests that exercised removed code; the adopted unit tests that
  remain (243, plus one new oracle test for `assign_blocks`) pass.

## What was changed

- **No dependencies.** mbrotli depends on `fearless_simd` (with
  `fearless_simd_macros`, `branches`) and `thiserror`. `src/simd.rs` provides
  the same vector types and operations in safe scalar Rust, so the kernels kept
  their generic `S: Simd` shape and their per-lane arithmetic; `thiserror`
  derives were replaced with hand-written `Display` and `Error` impls (a
  `#[error(transparent)]` variant forwards `source()` to the inner error's
  source, as thiserror does).
- **Scalar rewrites of three kernels** (same results, verified by tests):
  the static-dictionary lane comparison (`agreeing_lanes`) uses 64-bit SWAR,
  with the vector form kept as a test oracle; the block-assignment pass
  (`assign_blocks`) runs on `[f64; 8]` arrays, with mbrotli's scalar oracle
  kept as a test; `match_len` uses a fixed 16-byte stride.
- **Overflow checks.** krapfli builds release with `overflow-checks = true`.
  Bit masks in the shim and in the rewritten kernels are built by shifting a
  running bit or by constant shifts, so they need no checked shift amounts in
  hot loops (a variable `1 << lane` cost about 60% of encode time with
  checks on).
- **Visibility.** Every adopted item is `pub(crate)`; the public API is
  `compress`, `Params`, `Mode`, `Error` and the limit constants in `api.rs`.
- **Size hint.** `Params::size_hint` is accepted and ignored: at quality 10
  and 11 the reference encoder does not read it. The differential tests pass
  it to both encoders.
- **Streaming schedule (output fix).** mbrotli holds a block that fills
  exactly at the end of a Process call until it knows whether more input
  follows. The C encoder, as `krapfli-cref` drives it (512 KiB Process calls
  with no output space, output taken between calls), encodes such a block at
  once as not last, unless output from an earlier block of the same call is
  still waiting. When the encoder flushes there, C writes the block as a
  non-last meta-block plus an empty last one, and mbrotli wrote a single last
  meta-block (one byte shorter, different first byte). `api::compress` now
  replays C's call structure and tells the session (`StreamState::eager`)
  when to encode a full block. Found by the corpus comparison on
  `synthetic/base64-random-256k` and `synthetic/skewed-bytes-256k` (quality 10
  and 11, lgwin 19); covered by `tests/differential.rs`,
  `block_aligned_inputs_match`.
- **Switch-cost prologue.** `block_splitter.rs` computed C's
  `0.77 + 0.07 * byte_ix / 2000` as `0.77 + (0.07 / 2000) * byte_ix`; it now
  uses C's order of operations. No output difference was traced to it, but the
  rounding differs.
- **Memory (December 13, 2026).** mbrotli keeps the block splitter's arenas
  and the unclustered literal and distance histograms across meta-blocks, and
  grew the ring buffer, the command buffer and the output storage by doubling
  or by copying. The splitter and the builder now free that scratch where C
  frees it, and the three buffers grow to C's sizes; peak memory on 16 MiB of
  `silesia/mozilla` at window 22 fell from 207 MB to 159 MB (C: 155 MB). The
  output does not change. Details in `docs/development/SEED_ENCODER_AUDIT.md`,
  finding F-1.
- **Stream offsets.** mbrotli accepts a nonzero stream offset only with its
  `experimental` feature; here it is always rejected.

## google/brotli `master` versus v1.2.1

krapfli's reference is google/brotli v1.2.1 (`crates/krapfli-cref`). v1.2.0
and v1.2.1 have identical encoders. mbrotli tracks `master` at `4508218e`,
where 18 encoder files differ from v1.2.1. Review of
`git diff v1.2.1 4508218e -- c/enc`:

| Change on `master` | Affects q10/q11 output for krapfli's parameters? | In mbrotli 0.5.23? |
| --- | --- | --- |
| Base64 mode (`BROTLI_PARAM_BASE64_MODE`, `MAX_BASE64_REGIONS`; region detection in `backward_references.c`, forced literal splits in `metablock.c`, changed block encoding in `block_encoder_inc.h` and `brotli_bit_stream.c`) | No: off by default (`BROTLI_BASE64_MODE_DISABLED`), and with zero regions the metablock code takes the old path | **No** (no base64 code in mbrotli; not adopted. Upstream issue #1509 reports an out-of-bounds write in this C code) |
| `BROTLI_PARAM_SIMD_HASHER` and `ShouldUseSimdHasher` | No: chooses hashers below quality 10 only | No |
| `last_flush_pos` passed unwrapped instead of `WrapPosition(last_flush_pos)` in `encode.c` | No for inputs under 3 GiB (positions are equal there; krapfli's limits keep inputs far smaller) | No: mbrotli keeps `wrap_position`, as v1.2.1 does |
| `cached_backward <= max_backward` in the quickly hasher | No: quality 2 to 4 only | Not adopted (quality < 10 removed) |
| `BROTLI_DCHECK` bounds relaxed by one in `backward_references_hq.c` and hashers | No: debug assertions only | n/a |
| C89 declaration and loop-variable cleanups, compound-dictionary checks | No | n/a |

So no `master`-only change alters quality 10 or 11 output for the
parameters krapfli uses, and nothing in the kept code had to be changed back
to v1.2.1. The two output differences that were found (above) were mbrotli's
own, not `master` changes. The differential tests (`tests/differential.rs`) cover every
configuration krapfli uses, including all windows 10 to 24, all modes, all
block sizes, the size hint, and an input that crosses the 512 KiB feed chunk.

## Floating point: the C oracle is built without FMA contraction

The encoder's block splitting and cost models compare `f64` estimates, and a
near tie can go either way depending on rounding. Clang and GCC contract
`a * b + c` into a fused multiply-add by default when the target has one
(arm64), so the same v1.2.1 C source gives slightly different output on an
arm64 Mac than on x86-64, where baseline builds have no FMA. Rust never
contracts. On this repository's arm64 development machine the C oracle as
built before this change disagreed with krapfli-seed on 1 of 1,824 corpus
encodings (`synthetic/counter-u32-1m`, quality 11, lgwin 21: one literal block
assigned to another of two near-equal histograms; the 300,000-byte prefix
also differs at lgwin 22). Built with `-ffp-contract=off`, C agrees with
krapfli-seed on every input tested. `crates/krapfli-cref/build.rs` now passes
that flag, so the oracle has one output on every platform; covered by
`near_tie_block_split_matches`. Consequence: on arm64, krapfli's seeds for
such rare inputs now follow strict IEEE arithmetic instead of the C compiler's
contraction choices.

## Lints

The crate keeps `#![forbid(unsafe_code)]` and replicates the workspace lint
table in its own `[lints]` (Cargo.toml). Lints the adopted code does not
pass are relaxed there with a reason. Library sites per relaxed lint
(December 13, 2026, after the mechanical fixes: 247 digit-grouped literals,
lifetimes, doc links; recounted after the removals and lint fixes listed
below):

| Lint | Sites | Reason |
| --- | ---: | --- |
| `arithmetic_side_effects` | 775 | port of C integer arithmetic; overflow checks stay on in release |
| `indexing_slicing` | 445 | port of C array indexing; see the audit for the invariants |
| `as_conversions` | 0 | enforced since December 13, 2026; library casts go through the audited helpers in `src/cast.rs` and `src/compressor/core/hq/cast.rs` |
| `cast_possible_truncation` | 0 | enforced since December 13, 2026; library casts go through the audited helpers in `src/cast.rs` and `src/compressor/core/hq/cast.rs` |
| `inline_always` | 99 | kept from mbrotli (measured there) |
| `excessive_nesting` | 67 | function structure kept comparable with the C source |
| `cast_precision_loss` | 0 | enforced since December 13, 2026; library casts go through the audited helpers in `src/cast.rs` and `src/compressor/core/hq/cast.rs` |
| `cast_sign_loss` | 0 | enforced since December 13, 2026; library casts go through the audited helpers in `src/cast.rs` and `src/compressor/core/hq/cast.rs` |
| `too_many_arguments` | 19 | C function signatures |
| `disallowed_macros` | 14 | `debug_assert` 12, `debug_assert_eq` 2 |
| `too_many_lines` | 11 | C function structure |
| `cast_possible_wrap` | 0 | enforced since December 13, 2026; library casts go through the audited helpers in `src/cast.rs` and `src/compressor/core/hq/cast.rs` |
| `cognitive_complexity` | 4 | C function structure |
| `float_cmp` | 2 | exact comparisons the C source makes |
| `large_stack_arrays` | 1 | the 64 KiB output buffer in `api.rs` |
| `unreachable` | 1 | `shared/fixed.rs`, unreachable by construction |

Now enforced (zero sites, removed from the relaxed list on December 13,
2026): `disallowed_methods` (was 39; the library reaches those std methods
only through the checked helpers in `src/checked.rs`, each with a local
`#[allow]` and its reason), `unused_self` (was 4), `trivially_copy_pass_by_ref`
(4), `similar_names` (2), `unnecessary_wraps` (2), `needless_pass_by_value`
(1) and `match_same_arms` (1). Test modules allow `disallowed_methods` with
the workspace's test reason.

Some adopted error and configuration enums keep variants that only removed
code constructed; they carry `#[allow(dead_code)]` with a reason.

File length: the workspace gate limits source files to 600 lines. Nine adopted
files are longer (up to 1,147 lines, mostly because of their unit tests), and
splitting them would make upstream changes harder to compare, so
`scripts/check.sh` applies a 1,150-line limit to this crate instead.

## Performance

User CPU seconds for 20 files of the 456-file research corpus at quality 11,
lgwin 22, Apple M-series, release profile with overflow checks:

| Encoder | CPU |
| --- | ---: |
| C reference (krapfli-cref, v1.2.1) | 6.96 |
| mbrotli 0.5.23 with NEON (`fearless_simd`) | 3.72 |
| krapfli-seed (scalar, no dependencies) | 4.1 |

Without overflow checks: mbrotli NEON 3.55, krapfli-seed 3.97. The scalar
stand-in costs about 10% against mbrotli's SIMD build, above the 5% bar for
dropping SIMD; it was kept because it removes every third-party dependency
(and with it all `unsafe` outside the standard library) and is still faster
than the C encoder it replaces. Bringing `fearless_simd` back is mechanical:
the kernels kept their generic shape.

# krapfli-seed audit

Review of `crates/krapfli-seed`, the safe Rust seed encoder adopted from mbrotli 0.5.23 (commit
`f0ba888`), as of December 13, 2026, updated December 16, 2026 for the lint work. Scope: what an untrusted input to `krapfli-seed::compress`
can cause. Provenance, the line counts kept and dropped, and the lint history are in
`crates/krapfli-seed/PROVENANCE.md`; this document is about failure modes.

Evidence labels: [V] verified by reading code or running it; [M] measured; [I] inferred, not
tested directly.

## Summary

- No `unsafe`: the crate has `#![forbid(unsafe_code)]` and no dependencies outside the
  standard library. Memory corruption is not a possible outcome [V].
- Since December 16, 2026 the crate is held to the full workspace lint table. Where the
  original code would have panicked (an out-of-bounds index or an overflow, which the encoder's
  invariants rule out), the encoder now does the nearest harmless thing and keeps going, so a
  defect would produce a wrong stream, not a panic. krapfli decodes every candidate stream and
  compares it with the input before using it (`verify` in
  `crates/krapfli-encoder/src/pipeline/mod.rs`), so a wrong seed stream is rejected, not shipped
  [V]. Loops that could have stalled on a bad value have guards that always advance.
- The worst outcomes an input can cause are therefore a wrong stream that krapfli rejects, an
  allocation failure (abort), or long running time. None was found by review, the differential
  tests, or fuzzing [M].
- Running time is bounded by the same constants as the C encoder (tree search depth 64,
  bounded block-splitter iterations, histogram clustering in batches). Worst case is linear in
  the input with a large constant [I].
- Finding F-1 (resolved): peak memory was higher than the C encoder's on some inputs, and the
  CLI's memory estimate for the seed encoder was calibrated on C [M].
  Status, December 13, 2026: the estimate (`ENCODER_BYTES_PER_BYTE`) was raised from 16 to 20
  bytes per byte after measuring the encoder alone at quality 11. The cause was then isolated
  with a counting allocator and fixed (scratch kept across meta-blocks, buffers grown by
  doubling instead of to C's sizes; details under Findings). Peak resident memory is now
  within 10% of C's on the inputs measured (within 3% except on random bytes), and lower on a
  16 MiB binary at window 24. The
  estimate stays at 20: the worst case measured after the fix (17.7 bytes per byte without the
  input, 4 MiB of English text at window 24) plus the 10% margin rounds to 20.

## Panic paths

As of December 16, 2026 the crate relaxes no lint. Counts of library (non-test) sites that were
relaxed before that work, from `cargo clippy` [V]:

| Construct | Sites before | Now |
| --- | ---: | --- |
| Indexing and slicing (`indexing_slicing`) | 451 | 0, except 2 on compile-time constant tables in `compressor/core/cache_probe.rs` (each with a reason). Indexing goes through iterators, `get` with an early exit, or the helpers in `src/ix.rs` (a read out of bounds gives the default value, a write does nothing, a sub-slice is empty). |
| Arithmetic that can overflow (`arithmetic_side_effects`) | 778 | 0. Integer arithmetic is `saturating_*` by default and `wrapping_*` only where the C code means modular arithmetic or a comment states the bound. Division and shifts by non-constants are checked. |
| `as` conversions | 370 originally | 0 since December 13, 2026. Conversions go through the audited helpers in `src/cast.rs`, which hold the only remaining casts; test modules keep plain casts. |
| `unreachable!` | 1 | 0. The conversion in `shared/fixed.rs` has a harmless fallback. |
| `assert!` | 2 | 2. Both are compile-time `const` assertions (`h10.rs`, `literal_cost.rs`). |
| `debug_assert!` | 14 | 0. All were removed. |
| Disallowed std methods (`disallowed_methods`) | 39 | 0 outside `src/checked.rs`, whose helpers rule out the panic condition first (plus one `rotate_right(1)` in `shared/bitstream/context_map.rs`, each with a reason). |
| `unwrap`, `expect`, `panic!` | 0 | 0. Denied by the lint table outside tests. |

The other relaxed lints (`inline_always` 128, `excessive_nesting` 67, `too_many_arguments` 19,
`too_many_lines` 13, `cognitive_complexity` 4, `float_cmp` 2, `large_stack_arrays` 1) are
enforced too. The local exceptions that remain are 7 `inline_always`, 1 `too_many_arguments`
(`zopfli_iterate`) and 2 `float_cmp`, each with a measured or stated reason; see
`crates/krapfli-seed/PROVENANCE.md`.

How the absence of panics and of wrong output was checked:

1. Differential testing against the C encoder (the same algorithm, so any input that drives
   the Rust code out of bounds would have to be one on which the C code reads or writes out of
   bounds too): 3,000 generated cases at all 300 configurations, the conformance files, 96
   proptest cases, and 456 corpus files at 61,944 encodings, all identical [M]. After the
   December 16, 2026 lint work: 460 corpus files at the four default seed configurations (1,840
   encodings, 0 different), the crate's 262 tests including the differential tests, and 120
   comparison runs of krapfli's own output (60 files at efforts 1 and 5) identical to the
   build from before the change [M].
2. The fuzz target `fuzz/fuzz_targets/seed_diff.rs` (any configuration, inputs up to 64 KiB),
   run for 10 minutes with debug assertions on: 27,637 inputs, no panic and no difference
   (E-011 in `EXPERIMENTS.md`) [M]. That run predates the December 16, 2026 lint work and has
   not been repeated since; the debug assertions it relied on no longer exist.
3. Review of the sites that index with values derived from input bytes: hash bucket indexes
   (masked to the table size), distance and length codes (bounded by the window and by the
   prefix code tables), histogram indexes (byte values and context ids below the alphabet
   size), and block-split symbol ids (bounded by the number of histograms) [V].

Not covered: inputs larger than 1 GiB. The CLI refuses them, so they never reach the encoder
from krapfli; positions wrap at 2^30 (`wrap_position`) as in C, and that path is exercised only
by a unit test of the helper, not by a full-size encode.

## Arithmetic overflow

Release builds keep `overflow-checks = true`, but library code in this crate no longer relies
on them: arithmetic is saturating unless noted, so an overflow cannot panic. The adopted code
originally lost about 70% speed
with checks on; the cause was variable shift amounts in the scalar lane helpers and match
kernels (`<< lane`, `<< (k * 8)`), each of which needs a check. They were rewritten with running
bit masks and constant shifts, which cost about 3% instead (PROVENANCE.md, "Performance") [M].

Wrapping that the C code relies on (hash multiplications, the position counter, distance cache
arithmetic) is written with `wrapping_*`, so a wrap there is intended and not a panic [V].
Everything else saturates (December 16, 2026). A saturated value that the C code would have
overflowed on can only be reached through a violated invariant, and then the result is a wrong
stream that the CLI's decode-and-compare check rejects [V].

## Input-driven allocation sizes

All allocations go through `Vec` and are infallible: an allocation the system cannot satisfy
aborts the process. Sizes, for an input of `n` bytes, window `w` and block size `b` (at most
2^18 at quality 10 and 11) [V]:

| Structure | Size | Bounded by |
| --- | --- | --- |
| Binary tree hasher (H10) | 2 x 2^w x 4 bytes + 2^17 x 4 | window (128 MiB at `w = 24`, mostly untouched for small inputs) |
| Ring buffer | grows by doubling up to `2^(w+1)` plus a tail of `b`, then exactly that (C's size) | input and window |
| Zopfli nodes, match lists, literal costs | per block: `16 b`, `32 b`, `4 b` bytes | block size |
| Commands | 16 bytes per command, grown as C grows it (`n / 2 + n / 4 + 17` more per block when short) | metablock (at most 2^24 bytes) |
| Block splitter and clustering | proportional to the metablock's literals and commands times at most 100 histograms (bit sets); freed after each pass, as in C | metablock |
| Output | grows by doubling to the stream size | output |

No size is read from the input; all follow from the input length, the window, and the block
size, which krapfli chooses. With the CLI's 1 GiB input cap, the largest allocation is the
hasher at window 24.

## Recursion

None. A scan for functions that call themselves found only trait forwarding (`fmt`, `source`,
`new`, which call other types' functions of the same name), and the Huffman depth assignment
(`shared/huffman.rs`, `set_depth`) uses an explicit 16-entry stack, as in C [V].

## Adversarial time complexity

The encoder uses the C encoder's bounds [V]:

- H10 binary tree: each position descends at most 64 levels (`MAX_TREE_SEARCH_DEPTH`) and
  reports at most 128 matches.
- Zopfli: two passes per block at quality 11 (one at quality 10); each position considers the
  matches found plus at most the distance cache candidates.
- Block splitter: a fixed number of refinement iterations; histogram clustering works on
  batches of at most 64 and caps the number of histograms.

Highly repetitive input is the known slow case for this kind of encoder (long matches make
every tree descent reach the depth bound). The bounds above cap that case as they do in C [I].
Per-input running time against C was not compared on adversarial inputs; on the 20-file CLI
sample the Rust build takes less total CPU (E-011) [M].

## Unsafe in kept dependencies

None. The crate has no runtime dependencies. `fearless_simd`, `branches`, `borrowed-buf` and
`thiserror`, which mbrotli uses, were removed: SIMD lanes are scalar code (`src/simd.rs`), and
the error types implement `Display` and `Error` by hand [V]. Dev-dependencies: `krapfli-cref`
(the C oracle, with `unsafe` FFI, tests only) and `proptest` (already used in the workspace).

## Findings

- F-1 (memory, resolved December 13, 2026): the seed encoder's peak resident memory was
  higher than the C encoder's on some inputs (16 MiB of `silesia/mozilla` at window 22: 207 MB
  against 155 MB). A counting allocator that recorded the live allocations at the heap peak
  found the cause: the allocation sizes matched C, but mbrotli keeps per-meta-block scratch for
  reuse where C frees it, and grows some buffers by doubling where C allocates an exact size.
  At the peak (writing the second 8 MiB meta-block) the Rust heap held 206 MB: the block
  splitter's arenas (28 MB of switch bit sets for the literals alone, about 45 MB in all) and
  the unclustered literal histograms (23 MB) next to the clustered ones, which C has freed by
  then; a ring buffer of 16.8 MB where C's is 8.7 MB (`resize` doubled the 8 MiB prefix
  instead of growing it to the full layout); commands grown by doubling to 12.6 MB; and the
  output storage grown with `resize`, which copies and so keeps the old buffer's pages
  resident. Fixes, none of which changes the output: the splitter frees each arena after its
  pass and the builder frees the unclustered histograms after clustering, as C does; the ring
  buffer and the command buffer grow to C's sizes (`reserve_exact`); the output storage is
  reallocated fresh, as `GetBrotliStorage` does. The Zopfli buffers (nodes, match lists,
  literal costs, 14 MB per 256 KiB block) are still kept across blocks: freeing them as C does
  measured worse, because macOS's allocator keeps freed large blocks resident in its cache.
  Heap peak on that input: 206 MB before, 111 MB after. Peak resident memory, encoder alone,
  quality 11 (`seedtime`, input included; before, after, C):

  | Input | Window | Before | After | C |
  | --- | ---: | ---: | ---: | ---: |
  | 4 MiB of `silesia/dickens` | 22 | 86.0 MB | 77.5 MB | 77.3 MB |
  | 4 MiB of `silesia/dickens` | 24 | 86.0 MB | 78.4 MB | 77.3 MB |
  | 4 MiB of random bytes | 22 | 63.4 MB | 63.4 MB | 59.9 MB |
  | 4 MiB of random bytes | 24 | 63.4 MB | 63.4 MB | 58.0 MB |
  | 16 MiB of `silesia/mozilla` | 22 | 207.1 MB | 159.2 MB | 155.3 MB |
  | 16 MiB of `silesia/mozilla` | 24 | 323.1 MB | 294.1 MB | 320.9 MB |

  `ENCODER_BYTES_PER_BYTE` in `crates/krapfli-cli/src/batch/memory.rs` stays at 20: the worst
  case after the fix is 17.7 bytes per input byte (78.4 MB less the 4 MiB input, which the CLI
  counts as held), and 17.7 plus 10% is 19.5.
- F-2 (resolved): two byte-identity defects were found and fixed before wiring: the ISLAST
  streaming schedule (a final full block held back) and floating-point contraction in the C
  oracle build. Details in PROVENANCE.md.
- F-3 (resolved December 16, 2026): the panic lints were relaxed in this crate, which left about
  1,600 sites that could panic. They were rewritten to total forms (saturating or checked
  arithmetic, iterator or `get` indexing, the `src/ix.rs` helpers, no `debug_assert!`), and the
  crate now uses the workspace lint table. The C-identity tests were the guard for the rewrite:
  1,840 corpus encodings identical, 262 crate tests pass, and krapfli's own output is
  unchanged. The trade is that a defect now yields a wrong stream instead of a panic; the CLI
  rejects it because it decodes every candidate and compares it with the input. The cost was
  about 2% more CPU on English text at quality 11 (E-012). Not done: mutation testing of the
  crate, and a rerun of the `seed_diff` fuzz target after the change.

## Not reviewed

- Every one of the 451 formerly relaxed indexing sites individually; the review covered the
  sites indexed by input-derived values, and the December 16, 2026 rewrite made the rest total.
- Inputs over 1 GiB and position wrap-around in a full encode.
- Worst-case running time on crafted inputs, against C.
- Behavior on 32-bit targets (krapfli builds for 64-bit only).
- Allocation failure handling: an out-of-memory condition aborts, as for the rest of krapfli's
  infallible `Vec` use.
- The quality 0 to 9 code paths, which were removed rather than reviewed.

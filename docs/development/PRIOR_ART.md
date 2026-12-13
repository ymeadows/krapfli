# krapfli prior art (Phase 1)

Research date: December 11, 2026. Scope: existing Brotli encoders and high-effort techniques in other compressors. Security history, Anneal, and the recent mathematics survey are covered in other documents.

Conventions: every claim has a URL or a local path I read. "UNVERIFIED" marks things I could not confirm. "GUESS" marks expected gains that are my estimates, not measurements. I did not run any third-party build or benchmark (a build attempt was blocked by the sandbox policy), so there are no measurements of my own in this document; all numbers are quoted from the cited sources.

Local clones used for reading code are in `/private/tmp/claude-501/s/679239361894/scratchpad/prior-art/` (shallow clones; commit hashes below). Upstream Brotli is `/Users/adamricheimer/Development/krapfli/third_party/brotli-upstream` at v1.2.1 (tagged October 21, 2026).

---

## 1. Bottom line

1. **No one has publicly shipped a "zopfli for Brotli" that beats reference quality 11.** Every serious Brotli encoder I found is either a port of the C reference (aiming for byte identity at q10/q11) or a weaker encoder. The best I found claim parity, not a win (details in section 3). The one hit that sounded like a win (zig-libs) says "0.2 % below quality 11" and I cannot tell whether it means smaller or larger (UNVERIFIED, see 3.8).
2. **The reference q11 is already "zopfli-like" but shallow.** It runs a shortest-path parse with exactly two cost-model passes (`for (i = 0; i < 2; i++)`, `c/enc/backward_references_hq.c` line 910), and the block splitter, histogram clustering, and context map are computed once, after the parse, with no feedback into the parse. That structure is the main headroom (section 6).
3. **Best Rust foundation: M-Compressors/mbrotli** (safe Rust, byte-identical port of the C q0 to q11 pipeline, including `hq/zopfli.rs`, `hq/block_splitter.rs`, `hq/cluster.rs`, `hq/metablock.rs`; dual MIT OR Apache-2.0). Its risks are age (repo created August 23, 2026) and a bus factor that looks like one project. Fallback: dropbox/rust-brotli (older, BSD-3-Clause AND MIT, safe encoder core but allocator-trait design). rbrotli-enc is not a foundation for q11 (it stops at a fast quality-5 encoder).
4. The static dictionary, distance cache, and context modeling all have to be priced inside the parse to get real gains. Other compressors (zstd, lzham, LZMA, libdeflate) show the transferable pattern: state-aware DP plus entropy statistics refined over several passes.

---

## 2. Reference implementation and format

### 2.1 google/brotli (C reference)

- URL: https://github.com/google/brotli. License MIT. About 15.3k stars; pushed December 3, 2026 (GitHub API, queried today). Active.
- Qualities 10 and 11 are the "zopfli" levels: `ZOPFLIFICATION_QUALITY 10`, `HQ_ZOPFLIFICATION_QUALITY 11`, `MAX_ZOPFLI_LEN_QUALITY_10 150`, `MAX_ZOPFLI_LEN_QUALITY_11 325` (`c/enc/quality.h` lines 19 to 42 in the local checkout). Block splitting for the HQ path starts at `MIN_QUALITY_FOR_HQ_BLOCK_SPLITTING 10`, HQ context modeling at 7.
- High-effort techniques actually present in q11 (read from local source):
  - Binary-tree match finder (hasher H10) feeding all matches at each position into a DP. `c/enc/backward_references_hq.c`, `BrotliZopfliComputeShortestPath` (line 707).
  - Two-pass cost-model refinement: pass 0 prices literals from `ZopfliCostModelSetFromLiteralCosts`, pass 1 from the commands produced by pass 0 (`ZopfliCostModelSetFromCommands`), lines 910 to 928.
  - Distance-cache awareness in the DP (`ComputeDistanceCache`, `kDistanceCacheIndex/Offset`), static dictionary matches (`BrotliFindAllStaticDictionaryMatches`), and a bounded candidate queue (`StartPosQueue`, only the best few start positions are expanded).
  - After the parse: literal, command, and distance block splitting (`c/enc/block_splitter.c`; constants `kLiteralBlockSwitchCost = 28.1`, `kCommandBlockSwitchCost = 13.5`, `kMaxLiteralHistograms = 100`, `kMaxCommandHistograms = 50`), histogram clustering (`cluster.c`, up to 256 histograms), context map optimization, and a sweep over distance parameters `NPOSTFIX` 0 to 3 and `NDIRECT` in `BrotliBuildMetaBlock` (`c/enc/metablock.c` lines 126 to 176).
- Measured results: Brotli paper and Google's earlier comparison show q11 beating Zopfli deflate by roughly 20 to 26 percent on web corpora (see 2.6; the numbers come from a search snippet and I did not open the full table, UNVERIFIED).
- Reuse: MIT, fully reusable. Reading it is mandatory; porting it is what mbrotli, rust-brotli, andybalholm, and go-brrr already did.

Open and recent items of interest:
- PR #1640 "Optimize Brotli C high-quality (q10-q11) compression hot paths" (open, speed only, preserves bit-exact output): https://github.com/google/brotli/pull/1640. Not a ratio improvement. Useful hint that Google has not changed q11 output semantics recently.
- No commits since v1.2.1 touch the encoder's ratio (I read `git log v1.2.1..origin/master`; the visible commits are CLI, CI, and release attestation changes).

### 2.2 Issue 180 and issue 174

- Issue 180, "Improved matchfinder for high quality compression" (opened September 27, 2015 by ebiggers, closed January 27, 2016): https://github.com/google/brotli/issues/180. Proposes a binary-tree match finder like LZMA's. Reported on silesia (211,941,764 bytes) at q11: 51,973,280 bytes in 10m10s before, 51,609,618 bytes in 7m34s after (-0.70 percent size, -26 percent time). A later 16 MiB window test: 51,587,583 bytes in 12m29s before, 50,960,226 bytes in 8m08s after (-1.2 percent). Collaborator szabadka closed it: "this was implemented in #306". This is the origin of H10, which is why q10/q11 use a binary tree today. Lesson: a better match finder gave about 0.7 to 1.2 percent on large inputs, and Google accepted it.
- Issue 174, "Incompilable with Intel, few tweaks and options miissing" (September 2015): https://github.com/google/brotli/issues/174. A benchmark thread by a third party (Sanmayce) comparing speeds and ratios on text corpora (for example dickens 10,192,446 to 2,962,118 bytes). It contains no high-effort technique and no encoder work. It is not relevant to krapfli beyond showing that early q11 text results were a baseline someone compared to lzturbo, zstd, and gzip. Mark as low value.

### 2.3 The `recompression` branch

- It exists on the remote, but it is a dead pointer, not an experiment: `origin/recompression` is commit `0c5603e` ("Fix output parameter type for _BitScanReverse (#819)", July 9, 2020), 0 commits ahead and 623 commits behind master (`gh api repos/google/brotli/compare/master...recompression` returned status `behind`, ahead_by 0, behind_by 623). There is no recompression code on it. URL: https://github.com/google/brotli/tree/recompression.
- Other remote branches (`custom-dictionary`, `eustas-patch-1`, `test_*`, dependabot branches) are not about high-effort encoding.
- The `research/` directory in upstream contains `find_opt_references.cc` (generates "optimal (match-length-wise) backward references for every position" and writes a `.dist` file), `draw_histogram.cc`, `draw_diff.cc`, dictionary tools (`deorummolae`, `durchschlag`, `sieve`), and `brotlidump.py` (`research/README.md`). These are analysis tools for distance distributions in large-window Brotli, not a parser. `brotlidump.py` is useful as a stream-dump debugging aid for krapfli's tests. License MIT.

### 2.4 RFC 7932

- https://www.rfc-editor.org/rfc/rfc7932 (July 2016, Informational). Sections relevant to encoder search (from my reading of the spec outline; I read only the first 100,000 characters in detail, so the later appendices are UNVERIFIED beyond their section titles): section 2 and 9 (stream, meta-block structure), 3 (prefix codes, complex code length encoding), 4 (distances and the 4-entry last-distance ring buffer, NPOSTFIX 0 to 3, NDIRECT 0 to 120, not reset at meta-block boundaries), 6 (block switching, up to 256 block types per category), 7 (context modeling: four literal context modes, 64 literal contexts, 4 distance contexts, context maps with RLE), 8 and Appendix A and B (122,784-byte static dictionary, 121 transforms, copy lengths 4 to 24).
- Format ceilings that matter for headroom: window 10 to 24 bits, meta-block up to 16 MiB, up to 256 trees per literal or distance category.
- RFC 9841 (shared brotli / large window) is out of scope for krapfli's hard requirement (no custom dictionaries, no nonstandard large-window).

### 2.5 The Brotli paper

- "Brotli: A General-Purpose Data Compressor", Alakuijala, Farruggia, Ferragina, Kliuchnikov, Obryk, Szabadka, Vandevenne. ACM TOIS 37(1), 2019. https://research.google/pubs/brotli-a-general-purpose-data-compressor/ ; DOI 10.1145/3231935.
- The abstract says it analyzes "the main algorithmic blocks of its encoder" and identifies "open algorithmic and software engineering problems". I could not read the body (the ACM PDF returned HTTP 403 and no open copy surfaced), so the specific open problems and the benchmark tables are UNVERIFIED. Action item for Phase 2: obtain the PDF through a library or the authors' copy and extract the open-problems list, because it likely names exactly the headroom krapfli targets.

### 2.6 Zopfli (the model)

- https://github.com/google/zopfli. Apache-2.0, 3.6k stars, pushed December 10, 2026 (cloned at `ec2eabd`, 2026-11-20 in the local log). Active.
- Techniques (local source `src/zopfli/`):
  - `squeeze.c`: shortest-path parse (`GetBestLengths`, line 217) with a cost model that is **re-estimated from the previous pass's symbol statistics**, run for `numiterations` passes (`ZopfliLZ77Optimal`, line 446). Keeps the best-so-far block (by true encoded cost), and after a stall injects **randomized frequencies** (`RandomizeFreqs`, `lastrandomstep`, lines 96 to 109 and 486 to 516) to escape local minima. Also blends old and new statistics (`AddWeighedStatFreqs`, line 65).
  - `blocksplitter.c`: block splitting by repeated cost evaluation (`ZopfliBlockSplit`, min-cost search over split points), run on the output of a first LZ77 pass.
  - `katajainen.c`: length-limited Huffman by package-merge variant; `deflate.c` tries three block types and `OptimizeHuffmanForRle`.
  - `hash.c`, `cache.c`: hash chains with a longest-match cache.
- Measured effect of iteration count (from the ECT README, enwik8 to gzip): zopfli -i1 35,102,371 bytes, -i5 34,983,757, -i15 34,966,078, -i30 34,961,453; about 0.4 percent between 1 and 30 iterations with strongly diminishing returns, and 1m30s to 6m30s. https://github.com/fhanau/Efficient-Compression-Tool (README, "Performance"). The same table shows ECT -9 at 34,937,781, only 0.5 percent below zopfli -i1: the whole zopfli-class family is within about 1 percent of itself on enwik8.
- Reuse: Apache-2.0 is compatible with MIT distribution with attribution (NOTICE preserved). Algorithm ideas (randomized restarts, weighted stat blending) are directly portable and need no code copy.

---

## 3. Brotli encoders in other languages and projects

### 3.1 dropbox/rust-brotli

- https://github.com/dropbox/rust-brotli. License `BSD-3-Clause AND MIT` (Cargo.toml). 973 stars. Last push December 4, 2026; version 9.1.5. Clone at `bd4a1b6`. The 100 most recent commits span April 20, 2025 to December 4, 2026 (GitHub API), so it is actively maintained.
- What it is: a Rust port of the C encoder and decoder, `no_std`-capable, with a pluggable allocator trait (`alloc-no-stdlib`), plus a CLI, FFI, multithreaded compression (`src/enc/multithreading.rs`, `worker_pool.rs`), `catbrotli` for concatenating streams, and non-reference research features (stride detection `find_stride.rs`, `stride_eval.rs`, high-entropy detection, `prior_eval.rs`, `context_map_entropy.rs`).
- q10/q11 path: `src/enc/backward_references/hq.rs` (1,612 lines) and `hash_to_binary_tree.rs` (556 lines); dispatch at `backward_references/mod.rs` line 2606 (`if params.quality >= 11 { hq::try_create_hq_zopfli_backward_references } else { try_create_zopfli_backward_references }`). It also has a `q9_5` flag that treats q10 as "9.5" (`encode.rs` line 931 to 934). It follows the C structure, including the `ZopfliNode` array.
- Ratio vs C q11: I could not find a statement of byte identity or a published comparison in the README. UNVERIFIED. Needs a Phase 2 measurement.
- Unsafe: 114 occurrences of the word `unsafe` in `src`, but they are in `src/ffi/*`, `src/bin/brotli.rs` (seccomp, memory pools), and `src/enc/test.rs`. The encoder and decoder core carry none (grep over `src/enc` excluding `test.rs`). The `Cargo.toml` description states "All included code is safe". The alloc crate's `unsafe` feature is opt-in. There is no `forbid(unsafe_code)` attribute (grep found none), so safety is by convention.
- Design drawbacks for krapfli: edition 2015, MSRV 1.59, generic allocator traits throughout (`Allocator<ZopfliNode> + Allocator<u8> + ...`), C-style naming (`BrotliEstimateBitCostsForLiterals`), big generated tables (`static_dict_lut.rs` 134,643 lines, `log_table_16.rs`), and heavy FFI surface. All of that makes Anneal verification and a clean no-panic lint profile harder.
- Reuse: BSD-3-Clause and MIT, compatible. The dedicated stride and prior evaluation code (`prior_eval.rs`, `find_stride.rs`) is a possible source of ideas that go beyond the C reference.

### 3.2 google/rbrotli-enc

- https://github.com/google/rbrotli-enc. Apache-2.0, 20 stars, pushed December 3, 2026. Clone is shallow (the clone showed 1 commit); the web page reports 72 commits and 8 forks. No releases.
- Scope: "fast, safe Rust brotli encoder". Quality 5 is the recommended setting, "roughly the same compression ratio as quality 5 of the C Brotli encoder, but with 1.5-2x the performance". Qualities 3 or lower give a mode "roughly equivalent to C-Brotli's quality 2". Nothing above 5 (README, https://github.com/google/rbrotli-enc).
- Design (from reading the repo): workspace of `bounded-utils` (bounded slices and integers for removing bounds checks provably), `lsb-bitwriter`, `hugepage-buffer`, `safe-arch-macro` (safe SIMD entry points), and `lib` ("entirely written using safe code"). About 5,000 lines of Rust in total (`lib` is roughly 2,900 lines: `compress.rs` 706, `hashtable.rs` 812, `map_to_sym.rs` 646, `huffman.rs` 378, `metablock.rs` 298). The workspace denies `undocumented_unsafe_blocks` and `unsafe_op_in_unsafe_fn`, which means some `unsafe` exists in the helper crates (78 occurrences of `unsafe` in the tree).
- High-effort techniques: none. No optimal parsing, no block splitting beyond the single metablock path, no context modeling (UNVERIFIED for context modeling; I did not read `metablock.rs` end to end).
- Reuse: Apache-2.0, compatible. Worth borrowing only the `bounded-utils` idea (bounds-check elimination with types) and `lsb-bitwriter` for a fast bit writer. Not a foundation.

### 3.3 andybalholm/brotli (Go)

- https://github.com/andybalholm/brotli. MIT, 748 stars, last push November 27, 2026. Clone at `2ec8d1f`.
- The legacy path is a mechanical translation of the C reference with `c2go` (README), including `backward_references_hq.go`, `block_splitter*.go`, `cluster*.go`, with `zopflificationQuality` and `hqZopflificationQuality` branches in `encode.go` (lines 842 to 845). So it carries no extra q11 technique.
- New algorithms: package `matchfinder` (`pathfinder.go`, `zm.go`, `m4.go`, `bargain1..3.go`, `trio.go`) accessible via `NewWriterV2`. `Pathfinder` is "a MatchFinder that uses hash chains to find matches, and a shortest-path optimizer to choose which matches to use", with a literal cost table derived from byte frequencies (`pathfinder.go` lines 54 to 91 and 253 to 255). The README says the new levels beat the old ones "at least for compressing my test file, Newton's Opticks" and only "on levels 0 to 9"; it states no q10 or q11 improvement. Experimental, no SemVer guarantee.
- Reuse: MIT. Ideas only (cost heuristics are simple), no gains over reference q11 claimed.

### 3.4 molecule-man/go-brrr (Go)

- https://github.com/molecule-man/go-brrr. MIT, 150 stars, last push November 1, 2026. Clone at `7f3bd1f`.
- Pure Go encoder and decoder: "Encoded output is byte-compatible with the C reference implementation, release v1.2.1" (README line 27), with one exception for compound dictionaries at q3 and q4. Benchmarks claim speed (geomean one-shot compression 47.75 ms vs cbrotli 67.45 ms vs andybalholm 110.9 ms; decompression 4.16 ms vs 5.41 ms vs 9.65 ms) and make no claim to beat q11 in size. It contains a `zopfli_pipeline_test.go` that stress-tests the DP on periodic input around ring-buffer wrap; useful as a source of adversarial test inputs for the parser (the generator is visible in the file).
- Reuse: MIT. Its tests (cref comparison harness in `internal/creftest`, fuzz against C) are a template for krapfli's differential testing.

### 3.5 M-Compressors/mbrotli (Rust)

- https://github.com/M-Compressors/mbrotli. README says `MIT OR Apache-2.0` and the repository has both `LICENSE-MIT` and `LICENSE-APACHE` (GitHub's detector shows only Apache-2.0). `NOTICE` records that it is derived from google/brotli v1.2.0 commit `028fb5a` (MIT upstream license reproduced). Repository created August 23, 2026; 240 commits; releases up to v0.5.23 (November 19, 2026); last push December 6, 2026. Clone at `f0ba888`. Very new; the repository has `AGENTS.md` and `CLAUDE.md`, which suggests heavy AI-assisted development (my inference from the filenames, UNVERIFIED as to degree).
- Claims, quoted: "Production code in this crate forbids `unsafe`" (`#![cfg_attr(not(test), forbid(unsafe_code))]` at `src/lib.rs` line 567); "Qualities 0 to 11, with byte-for-byte comparisons against Google Brotli under equivalent streaming settings"; `docs/correctness.md` says qualities 0 to 11, windows 10 to 24 are byte-identical with Google Brotli v1.2.0 at upstream master `4508218e`, validated against the C encoder through a `google-brotli-ffi` test dependency. Its q11 path is fully ported: `src/compressor/core/hq/{zopfli.rs (1,604 lines), block_splitter.rs (1,555), cluster.rs, metablock.rs, h10.rs (1,146), cost.rs, literal_cost.rs, params.rs, utf8.rs, nodes.rs}`; zopfli.rs's header states it "Ports `c/enc/backward_references_hq.c`" and tests compare its command stream with the C search (`the_command_stream_matches_the_c_search`).
- Performance claim (their benchmark, not independently run): median compression speed 1.099x Google C Brotli across 96 corpus and quality pairs on an AMD Ryzen 9 7950X (README "Performance").
- Unsafe audit: the grep for `unsafe` outside doc comments shows hits at `src/compressor/core/hq/encoder.rs:911,916`, `hq/metablock.rs:579`, `hq/block_splitter.rs:1143`, `hq/zopfli.rs:1480`, `fragment.rs:142,248`, `compressor/core/stream.rs:341`, and `decompressor/core/stream.rs:2196,2274`. The hq hits all sit after a `#[cfg(test)]` marker (zopfli.rs test module starts at line 1381, encoder.rs at 751, metablock.rs at 370, block_splitter.rs at 891) and call the C FFI oracle. I did not verify `compressor/core/stream.rs:341`, `fragment.rs`, or the decoder lines individually (they may be test code too, UNVERIFIED; two `assume_init` calls in `decompressor/core/stream.rs` need checking). The crate's own statement is that non-test code forbids unsafe, and `forbid(unsafe_code)` is compiler-enforced, so unless those lines are in `#[cfg(test)]` the crate would not compile; most likely they are test-only.
- Dependencies: `fearless_simd` (pre-1.0 SIMD abstraction), `branches` (prefetch), `thiserror`, `libm`, `borrowed-buf`, all optional. Rust 1.89 required. SIMD code in the DP (`#[simd]` in `zopfli.rs`) is a verification complication.
- Includes a native Rust decoder (`src/decompressor`), which krapfli needs anyway for round-trip verification and `--recompress`. Decoder has resource budgets and claims no input panics.
- This is the closest thing to a ready starting point, but it is a **parity** port; it adds no search beyond q11.
- Reuse: MIT OR Apache-2.0 means MIT is available. The NOTICE file shows the Google MIT attribution chain; krapfli must carry both.

### 3.6 Weak or irrelevant Rust and other ports (found by search; summaries from search snippets only, UNVERIFIED)

- `OrelSokolov/brotli.cr` (Crystal): block splitting, clustering, and a zopfli-style parse at q10/q11; reported "about 0.5% smaller (q0) to about 4% larger (q11)" than C on Silesia. https://github.com/OrelSokolov/brotli.cr
- `verilith/verilith` PR 184: q10/q11 with a binary-tree match finder and a 3-pass optimal parse, but no context modeling or block splitting; the author attributes most of the gap to those. https://github.com/verilith/verilith/pull/184
- `amberframework/mica` PR 37: matches libbrotlienc byte-for-byte at q10/q11 "and removed the earlier optimal parser in the process". https://github.com/amberframework/mica/pull/37
- `velt-lang/velt` PR 2491 and 2545: q10/q11 currently same as q9. https://github.com/velt-lang/velt/pull/2491
- Takeaway: independent reimplementations repeatedly find that the parse alone is not enough; block splitting, clustering, and context modeling provide a large share of q11's advantage.

### 3.7 Third-party search for "beats q11" (negative result)

I ran web and `gh search repos` queries for "zopfli brotli", "brotli optimal parsing", "brotli recompress", and "smaller than quality 11". Nothing public beats q11 on size with a standards-compliant stream. One GitHub result (saninfor/ez-compression-benchmarks) advertises a proprietary "EZ" algorithm and "not available for commercial use", with no Brotli-compatible encoder; ignore.

### 3.8 zaxified/zig-libs brotli module

https://github.com/zaxified/zig-libs/blob/main/modules/brotli/README.md. States its `.q11` output on alice29.txt is 46,378 bytes (input 152,089), with the note "0.2 % below quality 11", and attributes the difference to "google's zopfli parse + static-dictionary words". Direction of the 0.2 percent is not clear from the page and the module explicitly lacks byte identity with google/brotli. UNVERIFIED and not a credible "beats q11" claim.

### 3.9 Answer: has anyone built something substantially equivalent to krapfli?

**No evidence that anyone has.** Closest items: (a) mbrotli and rust-brotli, which port q11 faithfully; (b) papers or blog posts about the Brotli encoder (the "brotli 11 trap" blog was in search results but I did not open it; UNVERIFIED); (c) ECT and zopfli, which do the analogous job for DEFLATE only. For the sake of the plan, treat the "Zopfli for Brotli" idea as open ground, with the caveat that my search tools do not search code in all of GitHub, so a private or obscure experiment is possible.

---

## 4. High-effort techniques in other compressors, and what transfers

For each: link to source, what it does, and what ports to Brotli.

### 4.1 Zopfli and ECT (DEFLATE)
- Source: https://github.com/google/zopfli/blob/master/src/zopfli/squeeze.c ; ECT's fork https://github.com/fhanau/Efficient-Compression-Tool/blob/master/src/zopfli/squeeze.c (Apache-2.0, 754 stars, pushed November 11, 2026).
- Technique: iterate parse then re-estimate costs from the parse's statistics, keep the best true-cost result, randomize on stagnation, split blocks by cost, optimize Huffman trees for RLE and header cost, try multiple block types. ECT adds more block-split search and multiple initial strategies (table in 2.6 shows ECT -9 about 0.5 percent below zopfli -i1 on enwik8 in gzip form).
- Transfer: the whole loop. For Brotli the "statistics" are richer (per-block-type, per-context histograms), which is exactly what the reference does not feed back.
- kzip (Ken Silverman, closed source, PNGOUT family): I did not find an inspectable source. UNVERIFIED; reported to try many block splits and a randomized search for DEFLATE. Not reusable (no source).

### 4.2 libdeflate level 12 (near-optimal parse)
- Source: https://github.com/ebiggers/libdeflate/blob/master/lib/deflate_compress.c (MIT). Level 12 settings (lines 4308 to 4314 locally): `max_search_depth = 300`, `nice_match_length = 258`, `max_optim_passes = 10`, `min_improvement_to_continue = 1`, `max_len_to_optimize_static_block = 10000`. Levels 10, 11 use 2 and 4 passes. The loop is `deflate_optimize_and_flush_block` (line 3680): run min-cost path, set costs from the resulting codes (`deflate_set_costs_from_codes`), repeat until a pass improves less than `min_improvement_to_continue` or `max_optim_passes` is hit, and keep the pass with the best true cost (`best_true_cost`). It also evaluates a literals-only alternative and a static-block alternative per block.
- Transfer: stopping rule based on true cost improvement; keeping the best pass; trying alternative encodings per block. Brotli's reference does a fixed 2 passes.

### 4.3 zstd btultra / btultra2 (optimal parser)
- Source: https://github.com/facebook/zstd/blob/dev/lib/compress/zstd_opt.c (BSD-3-Clause or GPL-2.0 dual, GitHub shows NOASSERTION; BSD option is MIT-compatible).
- Technique: price table from running symbol statistics (`ZSTD_litLengthPrice` line 301, `ZSTD_updateStats` line 360), a forward DP over up to `ZSTD_OPT_NUM` nodes (`ZSTD_compressBlock_opt_generic`, line 1083), repeat-offset state tracked in the DP, and for btultra2 a **seeding first pass** (`ZSTD_initStats_ultra`, line 1482: "make a first compression pass, just to seed stats with more accurate starting values") whose parse is thrown away and only the statistics kept.
- Transfer: the "throwaway first pass for statistics" pattern is what Brotli's pass 0 loosely does; krapfli can go further and seed from a full encode (with block splits) of pass 0.

### 4.4 7-Zip and xz LZMA optimum parser
- Sources: https://github.com/ip7z/7zip/blob/main/C/LzmaEnc.c (`GetOptimum`, line 1230, `kNumOpts = 1 << 11`, plus `GetOptimumFast` at 1981) and https://github.com/tukaani-project/xz/blob/master/src/liblzma/lzma/lzma_encoder_optimum_normal.c (public domain per the xz project; verify the file header before reuse).
- Technique: DP over positions with the node state carrying the LZMA state machine and the four recent distances, prices from adaptive probability models at the current position, cap on lookahead window (2048 nodes), "nice length" early exit.
- Transfer: Brotli's last-distance cache (4 entries, with 16 short codes including +-1,2,3 variants) makes the DP state expensive. LZMA's approach is to keep per-node state and accept heuristics. This is the same trade the reference makes with `ZopfliNode` carrying `dist_cache`. A multi-candidate-per-node variant (below) is the principled improvement.

### 4.5 LZHAM extreme parse
- Source: https://github.com/richgel999/lzham_codec/blob/master/lzhamcomp/lzham_lzcomp_internal.cpp ; `extreme_parse` at line 693. The repo has a public-domain dedication (LICENSE reads "THIS SOFTWARE IS IN THE PUBLIC DOMAIN", GitHub shows NOASSERTION). Last push January 17, 2023 (stale).
- Technique, quoted from the code comment: "The 'extreme' parser tracks the best node::cMaxNodeStates (4) candidate LZ decisions per lookahead character. This allows the compressor to make locally suboptimal decisions that ultimately result in a better parse. It assumes the input statistics are locally stationary over the input block to parse." Parallel parse threads, a streamlined Dijkstra over a dense node graph.
- Transfer: this is the most directly applicable idea for Brotli's distance-cache state. Keep K best (cost, distance-cache) states per position instead of one. The reference keeps one `ZopfliNode` per position (`BrotliInitZopfliNodes(nodes, num_bytes + 1)`), so a node reached by a cheaper path with a worse cache can mask a more expensive path with a cache that pays off later.

### 4.6 LZ4 HC optimal mode
- Source: https://github.com/lz4/lz4/blob/dev/lib/lz4hc.c (`LZ4HC_compress_optimal`). BSD-2-Clause. Simple forward DP with fixed prices (no entropy coder), so low transfer value. I did not read it in detail.

### 4.7 Suffix-array and exhaustive match finders; beam search
- Brotli's own H10 is a binary-tree match finder (all matches by increasing length, issue 180). For krapfli, exhaustive match finding means: every position gets all (length, distance) pairs that improve over shorter lengths. Options are binary tree (as H10), hash chains with unlimited depth (libdeflate `max_search_depth = 300` shows the style), and suffix-array or suffix-tree enumeration. I did not find a production LZ compressor using suffix arrays for the optimal parse among the sources above; ECT and zopfli use hash chains, xz and 7-zip use hash chains or BT, zstd uses BT or hash chain (`ZSTD_OPT_NUM` caps the matches per position). The suffix-array approach is covered by the sibling math survey and is not repeated here.
- Beam search: LZHAM's K states per position (4.5) is the closest production analogue. I did not find a compressor that calls it beam search; treat K-best-state DP as the transferable form.

### 4.8 Summary table: ideas to Brotli's format

| Idea | Source | Brotli analogue | Ported by anyone? |
|---|---|---|---|
| Cost re-estimation passes with best-so-far retention | zopfli, libdeflate | Reference does a fixed 2 passes, no best-so-far selection by true cost | partially (2 passes) |
| Random restarts on stagnation | zopfli `RandomizeFreqs` | none | no |
| Per-node K best states | LZHAM, LZMA | distance cache is state; reference keeps 1 | no |
| Statistics-seeding throwaway pass | zstd btultra2 | pass 0 (literal-cost estimate) | partially |
| True-cost stop rule and alternative block encodings | libdeflate | none | no |
| Block split by cost with feedback to parse | zopfli (split, then reparse) | reference parses first, splits after | no |
| Joint tuning of context modes, NPOSTFIX/NDIRECT, trees | brotli `BrotliBuildMetaBlock` | NPOSTFIX/NDIRECT swept once, in one pass | partially |

---

## 5. Foundation evaluation (Rust)

Evidence is from reading the code. I did not run or benchmark any of them.

| Criterion | mbrotli | dropbox/rust-brotli | google/rbrotli-enc | New design |
|---|---|---|---|---|
| q10/q11 pipeline present | Yes, byte-identity claimed and differential-tested vs C | Yes, port (identity unverified) | No (max q5) | Must write |
| License | MIT OR Apache-2.0 (+ upstream MIT attribution) | BSD-3-Clause AND MIT | Apache-2.0 | n/a |
| Unsafe in shipping code | None by `forbid(unsafe_code)` (non-test); the 11 grep hits to confirm are likely test-only | None in `src/enc`; present in ffi, bin, tests | Some (helper crates, documented) | Zero target |
| Code quality | Modern, documented modules, large test and fuzz suite; floats `f32` must mirror C | Direct C translation, allocator generics, edition 2015 | High, but small scope | n/a |
| Native Rust decoder (needed for verify and `--recompress`) | Yes, with budgets, claimed no-panic | Yes (`brotli-decompressor`) | No | Must write or reuse |
| Age and bus factor | 4 months old, one org, AI-assisted tooling visible | Years, Dropbox-origin, small maintainer set | New, Google, few stars | n/a |
| Anneal friendliness (my assessment) | SIMD via `fearless_simd` and heavy generics are obstacles; scalar path would be needed | Allocator traits and raw-ish indexing are obstacles | Bounded types are a plus | Best |
| Fit for K-state DP rework | Good: `ZopfliNode`, cost model, and h10 are separate modules | Fine but tangled by allocators | n/a | n/a |

Recommendation (my judgment from the evidence): **start from a port of mbrotli's hq modules (zopfli, cost, h10, block_splitter, cluster, metablock) as a byte-identical baseline, then diverge**; keep the C reference as a differential oracle. Pin the exact mbrotli commit and record it in `THIRD_PARTY_NOTICES.md` with both the mbrotli and Google MIT notices. Remove the SIMD dependency from the verified core (scalar paths first). If mbrotli's quality is lower than it appears (needs a Phase 2 differential check across the corpus), fall back to rust-brotli's hq.rs plus a rewrite of the allocator layer. Do not use rbrotli-enc as the base; take only bit-writer and bounds-elimination ideas.

Phase 2 checks needed before committing (not done here): (1) byte-compare mbrotli q11 against the pinned C v1.2.1 on Silesia, Canterbury, a web corpus (the same files the paper used), and the upstream `tests/testdata`; (2) same for rust-brotli; (3) audit the remaining `unsafe` grep hits in mbrotli; (4) run `cargo deny` and `cargo vet` on its dependency tree; (5) time q11 on large inputs for a speed baseline.

---

## 6. Ranked opportunities (all gain figures are GUESSES)

Gains are guessed relative to reference q11 output size, on typical web and text corpora, and are not additive.

1. **Closed-loop optimization: iterate parse, block split, clustering, and context map together.** Reference q11 parses with a global cost model (2 passes), then splits and clusters once. Replace with: encode, derive real per-block, per-context code lengths, re-parse with those prices, re-split, repeat while true size improves (libdeflate-style stop rule, zopfli-style best-so-far). GUESS: 1 to 3 percent. Rationale: zopfli iteration gave 0.4 percent for DEFLATE with one global table, and Brotli has many more tables whose prices the parse currently ignores; the other-language ports in 3.6 attribute most of q11's edge to splitting and context modeling, which suggests these stages carry the weight.
2. **Context-aware literal pricing in the DP.** The reference literal cost is context-free (`ZopfliCostModelSetFromLiteralCosts`, `literal_cost.c` estimates). Use the chosen literal context mode and context map to price literals by their actual context. GUESS: 0.5 to 1.5 percent on text, near zero on binary.
3. **K-best states per position for the distance cache (LZHAM-style).** Keep, say, 2 to 4 (cost, last-4-distances) states per position. GUESS: 0.3 to 1 percent; costs 2 to 4x parse time. Strongest on structured or tabular data with repeating distances.
4. **Search the metablock partition and per-metablock parameters.** Try different metablock boundaries (splitting at cost-optimal points via zopfli-style block-split search rather than fixed chunks), all four literal context modes, and NPOSTFIX/NDIRECT with the final parse instead of a pre-parse estimate. GUESS: 0.3 to 1 percent.
5. **Randomized restarts and statistic blending between passes (zopfli).** Cheap to add once opportunity 1 exists. GUESS: 0.1 to 0.4 percent (zopfli's own range was about 0.4 percent from 1 to 30 iterations).
6. **Exhaustive match finding and wider candidate sets.** Remove the reference's caps (`MAX_ZOPFLI_LEN_QUALITY_11 325`, the 8 best start nodes, long-copy quick step 16,384) subject to a budget; include all static dictionary transform matches and all distances in the cache neighborhood. GUESS: 0.2 to 0.8 percent; most of this overlaps with 3.
7. **Better entropy-code header optimization.** Choose between simple and complex prefix code forms, optimize code-length RLE (zopfli's `OptimizeHuffmanForRle` idea), and tune length-limited Huffman jointly with its serialization cost. GUESS: 0.1 to 0.5 percent; larger on small files where headers dominate.
8. **Histogram clustering improvements.** Reference clustering is greedy pairwise merge with a bounded candidate set (`kMaxNumberOfHistograms 256`). Try refinement (Lloyd-style reassignment of blocks and contexts) after the greedy pass. GUESS: 0.2 to 0.6 percent. Math-survey document may offer better algorithms.
9. **Recompression of existing .br files (`--recompress`).** Decode an existing stream, then re-encode the decoded bytes with krapfli. Expected gain is whatever 1 to 8 yield; tools like this for Brotli do not appear to exist. Product value is high, gain is the same as above.
10. **Scale-dependent effort:** use unlimited iteration budgets with early stopping for small files (web assets), where compress time does not matter. GUESS: small files (under 20 KB) may show larger relative gains from 7 and 4 (headers and parameters dominate). Unquantified.

Aggregate GUESS: a well-engineered combination of 1 to 6 might give 2 to 5 percent smaller than q11 on text and web assets, with at most 1 to 2 percent on already-compressed or high-entropy data. The wide range reflects that no one has published this experiment for Brotli, and that Zopfli's own gain over zlib -9 (about 3 to 8 percent on DEFLATE) came from a cruder baseline than q11.

---

## 7. Reuse plan under the MIT rule

| Source | License | Use |
|---|---|---|
| google/brotli v1.2.1 | MIT | Reference for algorithms, constants (static dictionary, transforms, tables), test vectors in `tests/testdata`. Port with attribution. |
| mbrotli | MIT OR Apache-2.0 | Candidate baseline for hq modules and decoder. Choose the MIT option, record commit and notices. |
| rust-brotli | BSD-3-Clause AND MIT | Backup foundation; ideas from `prior_eval.rs`, `find_stride.rs`. |
| rbrotli-enc | Apache-2.0 | Idea reuse (`bounded-utils`, `lsb-bitwriter`) only. |
| zopfli, ECT | Apache-2.0 | Ideas; copy only with NOTICE if code is taken. |
| libdeflate | MIT | Ideas (pass loop, stop rule). |
| zstd | BSD-3-Clause or GPL-2.0 (dual) | Ideas only; do not take the GPL option. |
| LZMA (7-zip, xz) | Public domain / check headers | Ideas. |
| LZHAM | Public domain statement (GitHub shows NOASSERTION; license text is in the repo) | Ideas. |
| andybalholm/brotli, go-brrr | MIT | Test harness ideas, adversarial inputs. |
| kzip | Closed source | Not reusable. |

---

## 8. Items I could not verify

- Body of the Brotli paper (ACM PDF blocked, HTTP 403); its benchmark table and open-problem list.
- Whether rust-brotli's q11 is byte-identical to C, and any measured ratio difference.
- Whether every `unsafe` hit in mbrotli outside `hq/` is test-only.
- Compression ratios or speeds of any project in my own runs (none were run).
- Details of kzip.
- Search-snippet-only claims in 3.6 and 3.8 (brotli.cr, verilith, mica, velt, zig-libs).
- The "brotli 11 trap" blog and Google's older web-corpus comparison table (https://loke-dev-lokedevs-projects.vercel.app/blog/the-brotli-11-trap was returned by search but not opened).
- RFC 7932 appendix details beyond the section outline.

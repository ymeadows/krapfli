# Project: krapfli (Extreme Brotli Compression)

## Objective

The project name is krapfli. The crate, the CLI executable, and the repository all use this name.

Develop an open-source, ultra-high-effort Brotli encoder, written in Rust, that produces smaller compressed files than Google's reference Brotli encoder at quality 11, while maintaining complete compatibility with existing standard Brotli decoders.

Conceptually, this project should be to Brotli what Zopfli is to DEFLATE.

The primary use cases are static web asset precompression, CDN content distribution, software distribution, and archival workloads where data is compressed once and decompressed many times.

This is an experimental compression research project, not merely a wrapper around existing Brotli compression settings.

## Design priorities

In order of importance:

1. Correctness, security, and full standards compatibility.
2. Minimum compressed output size.
3. Preservation of fast decompression.
4. Reasonable decoder memory requirements.
5. Compression memory consumption.
6. Compression speed.

Compression speed is deliberately a low priority. Spending 10x, 100x, or even 1,000x more CPU time than Brotli quality 11 is acceptable if it yields meaningful improvements in compressed size.

## Hard requirements

- Output must be a valid RFC 7932 Brotli stream.
- Existing unmodified Brotli decoders must be able to decompress the output.
- Output must be suitable for HTTP Content-Encoding: br.
- Do not introduce a new compression format.
- Do not require custom external dictionaries, modified decoders, nonstandard large-window extensions, or preprocessing that requires reversal by the decoder.
- Preserve the original input byte for byte.
- Retain the smallest valid output found during optimization.
- Provide deterministic output when configured with a fixed seed and deterministic search budget.
- Preserve upstream licensing and attribution.
- Prefer a permissive MIT license for the resulting project.
- The implementation language is Rust. All of krapfli's own compression logic (match finding, parsing, block splitting, entropy coding, bitstream serialization, decoding for verification and recompression, search) must be Rust. The one permitted exception is the baseline: krapfli may call the original, unmodified Google C encoder (pinned version, vendored with its license) to produce the baseline encoding that serves as the fallback and as a starting point for optimization. That call must be isolated in a single small, optional component (a dedicated crate or a subprocess call), which with the C interface (decision D-003 in EXPERIMENTS.md) is the only place FFI or `unsafe` may appear, and only the C encoder is linked, never the C decoder. krapfli must also build and work without this component, using its own Rust baseline.
- Pin the Rust toolchain (rust-toolchain.toml), declare an MSRV, and commit Cargo.lock.
- Code from other open-source projects may be reused or ported when its license is compatible with MIT distribution (for example MIT, BSD, Apache-2.0, Zlib). Record every reuse in THIRD_PARTY_NOTICES.md with source URL, commit, license, and what was changed. Do not copy code under GPL, LGPL, or unclear licenses.

## Security requirements

Security is a first-class design goal, not a later hardening pass. Every input, including the file to compress and any .br stream given to --recompress, must be treated as attacker-controlled.

### Learn from Brotli's security history

Study these in Phase 1 and write a docs/development/SECURITY_ANALYSIS.md that covers root cause, bug class, the fixing commits, and how krapfli makes each class impossible:

- CVE-2026-111497 ("Node2Shell" / "Broccoli2Shell", GHSA-9v8h-qqgm-4m35, October 2026): out-of-bounds write in the C decoder (c/dec/decode.c) affecting Brotli 1.0.3 through 1.2.0, classified CWE-252 (unchecked return value), leading to memory corruption and remote code execution. Fixed in 1.0.10, 1.1.1, and 1.2.1. Read the four fixing commits linked from the advisory.
- CVE-2025-6176 (2025): decompression-bomb denial of service through unbounded Brotli output.
- CVE-2020-8927: integer overflow in the C library for inputs or chunks larger than 2 GiB.
- Any other advisories, OSS-Fuzz findings, or security fixes found in google/brotli, dropbox/rust-brotli, brotli-decompressor, andybalholm/brotli, and other implementations.

### Bug classes that must be impossible by construction

- Memory corruption (out-of-bounds read or write, use-after-free, uninitialized reads, data races): all krapfli crates carry `#![forbid(unsafe_code)]`. An exception requires a written justification, isolation in a dedicated module, a machine-checked Anneal proof of UB-freedom, and clean Miri runs. The target is zero unsafe code.
- Ignored errors (the CWE-252 class): no discarded `Result` or `Option`. Deny `unused_must_use`, `clippy::let_underscore_must_use`, and `let _ =` on fallible calls. All fallible functions return `Result` with a typed error enum, and state-machine transitions are encoded in types so an error state cannot be continued from.
- Integer overflow, underflow, and truncation: build release artifacts with `overflow-checks = true`. Deny `clippy::arithmetic_side_effects`, `clippy::cast_possible_truncation`, `clippy::cast_sign_loss`, `clippy::cast_possible_wrap`, and bare `as` casts in favor of `try_from` or explicitly checked, saturating, or wrapping operations. Test inputs and offsets beyond 2 GiB and 4 GiB.
- Panics as denial of service: library code must not panic on any input. Deny `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::indexing_slicing`, `clippy::unreachable`, and `clippy::todo` outside tests. Fuzzing treats any panic as a failure.
- Resource exhaustion: every decode path (recompression input and round-trip verification) enforces an explicit maximum output size and a memory budget, and rejects streams that exceed them. All allocations sized from untrusted data use fallible allocation (`try_reserve`) under the configured memory limit. Search loops are bounded by the iteration, time, and memory budgets and must terminate.
- Malformed input: the decoder used for --recompress must reject every invalid stream with an error and must never produce output for a stream the reference decoder rejects.
- Invalid output: the encoder must never emit a stream that is not valid RFC 7932. Every candidate is decoded and compared byte for byte with the input before it can be retained or written.

### Supply chain and process

- Minimize dependencies. Every dependency must be justified, pinned, and pass `cargo deny` (advisories, licenses, bans, sources) and `cargo audit` in CI with zero unresolved findings.
- Use `cargo vet` or an equivalent audit record for third-party crates.
- No build scripts or proc macros that download or execute external content.
- CLI file handling: never overwrite input, write output atomically (temp file plus rename), refuse to follow surprising paths, and do not echo untrusted bytes to the terminal.
- Provide SECURITY.md with a threat model and a vulnerability reporting process.
- Continuous fuzzing in CI, and prepare an OSS-Fuzz integration once the project is public.

## Phase 1: Prior art and source-code research

Investigate existing research, implementations, forks, issues, pull requests, experimental branches, and academic literature relating to extreme Brotli compression.

Start with:

- https://github.com/google/brotli
- https://github.com/google/zopfli
- https://github.com/dropbox/rust-brotli
- https://github.com/google/rbrotli-enc
- https://github.com/andybalholm/brotli
- https://github.com/M-Compressors/mbrotli
- https://github.com/molecule-man/go-brrr
- https://github.com/google/brotli/issues/180
- https://github.com/google/brotli/issues/174
- https://github.com/google/brotli/tree/recompression
- https://www.rfc-editor.org/rfc/rfc7932
- https://research.google/pubs/brotli-a-general-purpose-data-compressor/

Also investigate:

- https://github.com/google/anneal (formal verification for Rust programs in Lean 4, Apache-2.0, alpha quality). Determine its current capabilities, limits, supported Rust subset, and how to structure krapfli so that as much of it as possible is verifiable.
- Existing Lean 4, Coq, or F* formalizations of DEFLATE, Huffman coding, LZ77, or Brotli that could seed specifications.
- Brotli security advisories and fixes, as listed under Security requirements.
- Conformance and test-vector suites in existing Brotli projects, as listed under Phase 8.

### Recent mathematical and algorithmic advances

There have been many mathematical breakthroughs in recent months, including results found or assisted by AI systems. Survey results from roughly the last 12 to 18 months and assess whether any of them can improve krapfli. Do not rely on memory for this. Search current sources (arXiv, conference proceedings, research blogs, announcements from AI labs) and cite each result.

Candidate areas include:

- Shortest-path and dynamic-programming algorithms (optimal parsing is a shortest-path problem on a DAG with state-dependent costs).
- String algorithms: suffix arrays, LCP structures, compressed indexes, longest-previous-factor computation, and bounds on LZ77 parsing.
- Optimal and length-limited prefix codes, and joint optimization of code tables with their serialization cost.
- Clustering and partitioning (histogram clustering, block splitting, context-map construction) and related combinatorial optimization results.
- Information-theoretic bounds that indicate how much headroom remains in the Brotli format.
- Machine-discovered algorithms and heuristics (for example from evolutionary or LLM-driven program search).
- Newly formalized mathematics in Lean and Mathlib that would make krapfli's proofs easier.

For each candidate, record what the result says, why it might apply, the expected benefit, and a verdict (adopt, experiment, or reject with reason). Write this up in docs/development/MATH_SURVEY.md. Reporting that nothing applies is an acceptable outcome. Do not invent or overstate applicability.

Look for implementations of optimal parsing, iterative entropy-cost optimization, exhaustive LZ77 match finding, suffix-array match finders, beam search, and high-effort entropy coding in other lossless compression projects as well.

Determine whether anyone has already implemented functionality substantially equivalent to this proposal. Reuse or port suitable existing work when licensing permits, following the reuse rule under Hard requirements.

Produce a docs/development/PRIOR_ART.md document summarizing findings, relevant algorithms, links, and opportunities for improvement.

## Phase 2: Understand the reference encoder

Start by examining the current Google Brotli C implementation. Pin a specific upstream commit so that all benchmarks and experiments are reproducible.

The C implementation is the reference for behavior and the baseline for benchmarks, and krapfli may call it for the baseline encoding, but krapfli's own algorithms must be Rust. A faithful Rust port of the reference pipeline is not required. Evaluate the possible foundations and choose one based on evidence, for example: a Rust intermediate representation of a Brotli stream (commands, block splits, context maps, prefix codes) that can be parsed from any valid stream, optimized, and re-serialized, seeded from the C encoder's output; an extension of dropbox/rust-brotli or google/rbrotli-enc; or a full Rust port. Weigh achievable compression, license, code quality, amount of unsafe code, and how well the code lends itself to Anneal verification. Record the decision and its rationale in docs/development/ENCODER_ANALYSIS.md.

Study the entire high-quality compression pipeline, especially:

- c/enc/quality.h
- c/enc/params.h
- c/enc/backward_references_hq.c
- c/enc/hash.h and match-finder implementations
- c/enc/block_splitter.c
- c/enc/block_splitter_inc.h
- c/enc/metablock.c
- c/enc/brotli_bit_stream.c
- c/enc/entropy_encode.c
- c/enc/histogram.c
- c/enc/cluster.c
- c/enc/encode.c

Verify filenames and implementation details against the pinned revision.

Identify every material heuristic, search limit, iteration count, pruning rule, fixed-size candidate queue, early termination condition, and approximate cost function that trades compression density for compression speed or encoder memory.

Pay particular attention to:

- Zopfli candidate limits.
- Maximum distinct copy-length search limits.
- Match-finder traversal depth.
- Long-match skipping heuristics.
- Short-distance and distance-cache search.
- Iterative cost-model refinement.
- Dictionary match enumeration.
- Block splitting and histogram clustering.
- Context modeling.
- Distance-code parameter selection.
- Huffman tree construction and serialization.

Do not assume that increasing a constant is safe. Investigate associated data structures, integer widths, format constraints, memory allocations, and invariants.

Document the architecture and optimization opportunities in docs/development/ENCODER_ANALYSIS.md.

## Phase 3: Build a reproducible benchmark framework

Build the benchmark framework before implementing substantive encoder changes.

Use Python with uv for benchmark orchestration and analysis. The compression engine is Rust. The pinned C reference encoder and decoder are built only as benchmark and test tooling.

Include representative data from:

- Canterbury Corpus.
- Silesia Corpus.
- Calgary Corpus.
- Large Text Compression Benchmark, including enwik8 where practical.
- Real-world JavaScript bundles.
- Minified and unminified CSS.
- HTML.
- JSON.
- XML.
- SVG.
- WebAssembly.
- Source code.
- General binary files.
- Very small files.
- Highly repetitive inputs.
- Random and already-compressed inputs.

Prioritize real-world web assets of different sizes. Preserve representative individual files rather than only testing concatenated archives.

Separate development and held-out evaluation corpora to reduce overfitting. Document the provenance, licensing, checksums, and versions of benchmark files.

Benchmark against:

1. Unmodified Google Brotli quality 11 using default settings.
2. Unmodified Google Brotli quality 11 using a 24-bit window.
3. Best results from an extensive search of legal unmodified Brotli encoder parameters.
4. Other relevant Brotli implementations, including experimental Rust Brotli modes.
5. Earlier versions of this project's encoder.

For each run, measure:

- Original byte count.
- Compressed byte count.
- Percentage improvement over each baseline.
- Compression wall-clock time.
- Compression CPU time.
- Compression peak memory.
- Decompression throughput using an unmodified reference decoder.
- Decompression peak memory.
- Successful byte-for-byte round trip.

Report per-file results, per-category results, aggregate compressed bytes, median improvements, worst-case results, and the percentage of files improved.

Generate machine-readable JSON or CSV results and human-readable Markdown reports.

Never claim an improvement unless it is supported by actual benchmark measurements.

## Phase 4: Establish a parameter-search baseline

Before modifying compression algorithms, implement a best-of-many search over the legal parameters of the existing encoder.

Investigate:

- Quality levels, including lower levels that occasionally produce smaller results.
- Compression mode.
- Sliding-window size.
- Input block size.
- Literal context modeling options.
- Distance postfix bits and direct distance-code counts.
- Input-size hints.
- Other applicable public encoder parameters.

Determine which settings genuinely affect the encoder's high-quality behavior rather than assuming every parameter is honored.

Keep the smallest valid result.

Support parallel candidate evaluation and cache duplicate effective configurations.

This establishes a strong baseline and quantifies how much improvement is possible without changing the underlying encoder.

Algorithmic improvements must be measured separately from gains obtained merely by tuning existing settings.

## Phase 5: Expose internal search controls

Make relevant internal high-quality search parameters configurable.

Potential parameters include:

- Number of cost-model refinement iterations.
- Number of candidate starting positions.
- Maximum match lengths explored individually.
- Match-finder search depth.
- Candidate queue capacity.
- Number of retained alternative parsing states.
- Long-match skipping thresholds.
- Block splitter refinement iterations.
- Histogram clustering search effort.

Preserve a baseline mode. It does not need to reproduce the Google C encoder byte for byte: krapfli may call the pinned, unmodified Google C encoder at quality 11 for the baseline. Every optimized result is compared with that baseline and the smaller of the two is kept, so krapfli's output is never larger than reference quality 11. Internal search controls that correspond to upstream constants should default to the upstream values so that their effect can be measured one at a time.

Make changes incrementally and benchmark each independently.

Identify which controls improve compression, which have negligible impact, and which produce regressions. Do not assume that greater search effort always yields better results.

## Phase 6: Implement genuine high-effort compression algorithms

Explore the following approaches, prioritizing experiments based on measured improvements.

### A. Iterative cost-model optimization

Generalize Brotli's existing high-quality parsing and cost-model refinement into a configurable iterative algorithm inspired by Zopfli.

Repeatedly:

1. Generate an LZ77 command sequence using an estimated cost model.
2. Optimize the entropy coding and block structure.
3. Serialize a valid candidate bitstream.
4. Measure its actual encoded size.
5. Update the cost model based on the resulting symbol distributions.
6. Repeat.

Retain the best result across all iterations.

Investigate convergence detection, cost-model smoothing, randomized perturbation, multiple starting conditions, and techniques to escape local minima.

Ensure that every candidate starts from a consistent encoder state, including distance history and preceding context.

### B. More exhaustive LZ77 match finding

Investigate increasing the number and diversity of matches examined at each input position.

Explore:

- Deeper binary-tree traversal.
- Hash-chain alternatives.
- Suffix arrays.
- Longest common prefix structures.
- More comprehensive enumeration of legal dictionary matches.
- Retention of shorter matches that may enable better subsequent parsing.
- Different distances with identical match lengths.

Consider matches based on their encoded cost and impact on future distance-cache state, not only their length.

Do not merely increase the sliding-window size beyond standard Brotli limits.

### C. Multi-state optimal parsing

Investigate whether the existing shortest-path parser discards potentially useful parsing states because of approximate cost modeling or limited candidate retention.

Explore:

- Beam search.
- Multiple candidate paths per input position.
- Distance-cache-aware parsing states.
- K-best parsing algorithms.
- Diverse candidate paths.
- Improved dominance and pruning rules.

Acknowledge that globally optimal parsing is difficult because future costs depend on previous parsing decisions and the resulting entropy model.

### D. Meta-block and entropy optimization

Investigate:

- Alternative meta-block boundaries.
- Better literal, command, and distance block splitting.
- Joint optimization of block structure and LZ77 parsing.
- More thorough context-map optimization.
- Alternative histogram clustering.
- Better distance-code parameter selection.
- Huffman tree serialization overhead.
- Selection between compressed and uncompressed meta-blocks.
- Other legal bitstream representations of identical data.

Measure actual serialized bit counts, including headers and metadata overhead, rather than relying exclusively on estimated entropy.

### E. Search across competing strategies

Create a framework where multiple encoder strategies can compete on the same input.

Support:

- Deterministic parameter sweeps.
- Coordinate descent.
- Randomized search with a fixed seed.
- Evolutionary search where useful.
- Multiple initial parsing strategies.
- Adaptive allocation of additional effort to promising candidates.
- Reuse of intermediate match-finding results.
- Parallel evaluation of independent candidates.

Avoid implementing elaborate search techniques unless benchmarks demonstrate their value.

## Phase 7: User-facing interface

Create a standalone CLI named krapfli.

Example interface:

    krapfli input.js -o input.js.br
    krapfli --effort 100 input.js
    krapfli --iterations 50 --threads 8 input.js
    krapfli --time-limit 300 input.js
    krapfli --memory-limit 2G input.js
    krapfli --recompress input.js.br -o optimized.js.br

Support:

- Standard input and output.
- Configurable optimization effort.
- Compression time budgets.
- Memory budgets.
- Thread limits.
- Iteration limits.
- Deterministic random seeds.
- Verbose optimization statistics.
- Machine-readable statistics.
- Recompression of existing standard Brotli files.

Implement effort presets approximately corresponding to:

- 1x: Baseline-quality compression.
- 10x: Moderate additional effort.
- 100x: Extreme compression.
- 1000x: Research-grade compression.

These are approximate effort targets, not guaranteed runtime multipliers.

Always preserve the best validated candidate. Where practical, return it gracefully when the search budget is exhausted or optimization is interrupted.

Do not overwrite original input files by default.

After demonstrating meaningful compression gains, expose a stable library API and consider Python bindings.

## Phase 8: Correctness, verification, and quality gates

All gates in this phase run in CI and block merging. A gate may be changed only by a documented decision in docs/development/EXPERIMENTS.md, never by silently lowering a threshold or adding an unexplained exemption.

### 8.1 Formal verification with Anneal and Lean 4

Use https://github.com/google/anneal to prove correctness properties in Lean 4, focused on the highest-value and highest-risk code rather than the whole encoder. Anneal is alpha software, so pin its version, track what it can and cannot handle, and treat its receipts as evidence rather than absolute truth. See docs/development/VERIFICATION.md for the measured capabilities and limits.

Scope decision (December 11, 2026, after the feasibility spike):

- Proofs target the small, stable, scalar code that touches untrusted input or defines the format. The optimizers are not proof targets: every candidate they produce is decoded and compared with the input before it can be kept, so an optimizer bug can cost bytes but cannot produce a wrong output.
- Verified functions live in a small dedicated crate written in the Rust subset Anneal accepts (no iterators, closures, `slice::get`, trait-operator calls, or floating point; `while` loops with indexes). In that crate only, plain indexing is permitted where Anneal proves it cannot panic. The rest of the workspace keeps the strict lint set.
- Anneal does not run natively on macOS. Local development uses the Linux container script in verification/anneal/. The authoritative result is an unpatched, pinned Anneal release on x86-64 Linux in CI. Do not fork or patch Anneal's trusted code.
- Maintain specifications and proofs in the repository. A proof that stops checking is a build failure.
- Commit the Anneal receipt. Any item listed as assumed or axiomatized must have a written justification, and the count of assumptions must not grow without review. No `sorry` and no unreviewed axioms in merged proofs.

Proof targets, in priority order:

1. Bit reader and bit writer arithmetic: no undefined behavior, panic, or overflow, and the accumulator invariants hold.
2. Distance-cache update and short-code resolution, and literal context-ID computation, against a Lean model of RFC 7932.
3. Prefix-code validity checks used when parsing untrusted streams (Kraft sum, maximum code length of 15 bits).
4. Insert, copy, block-length, and distance code tables: encoding then decoding a value returns the value.

Stretch targets, attempted only after the above and only where the cost is reasonable: prefix-code construction, per-element serialization round trips, and LZ77 command replay. The end-to-end theorem decode(encode(x)) = x is out of scope for Anneal today and is covered by round-trip verification of every output, property tests, differential tests, and fuzzing. Reuse existing Lean developments where licenses permit (Mathlib Kraft and prefix-code results, cslib Huffman optimality, lean-zip).

Document the verification status in docs/development/VERIFICATION.md: what is proven by Anneal against the Rust code, what is proven only in a Lean model, what is assumed, what is only tested, and why.

### 8.2 Testing requirements

Coverage and mutation thresholds (measured over all library crates, excluding only generated code and the thin CLI `main`):

- Line coverage: at least 95% (cargo-llvm-cov).
- Region or branch coverage: at least 90%.
- Function coverage: 100%. Every function is exercised by at least one test.
- Modules on the correctness-critical path (bit I/O, entropy coding, serialization, command generation, any decoder code): 100% line coverage.
- Mutation score: at least 90% of viable mutants caught across the library (cargo-mutants), and at least 95% in the correctness-critical modules. Every surviving mutant must be either killed by a new test or recorded in a reviewed exclusion list with a reason (for example an equivalent mutant or a pure performance heuristic that cannot change validity). Mutants that survive in size-optimization heuristics should be checked against a benchmark-based size assertion where practical.
- Coverage and mutation scores must not decrease between commits on the main branch.
- Every bug fix lands with a regression test that fails before the fix.

Required test types:

- Unit tests for every module.
- Round-trip tests using the unmodified Google Brotli C decoder (version 1.2.1 or later, which includes the CVE-2026-111497 fix).
- Cross-validation with at least two independent decoders, for example brotli-decompressor (Rust) and andybalholm/brotli (Go), plus a browser.
- Differential tests against the pinned C reference: krapfli output is never larger than the reference quality 11 output for the same input, and re-serializing a parsed reference stream decodes to identical bytes.
- Property-based tests (proptest or bolero) for round trip, determinism, never-larger-than-baseline, and budget adherence, with at least 10,000 cases per property in CI and a larger nightly run.
- Fuzz tests (cargo-fuzz with libFuzzer) with separate targets for the encoder, the recompression decoder, and the CLI argument and I/O layer. Each target runs at least 10 minutes per pull request and at least 24 CPU-hours before any release, with zero crashes, panics, timeouts, or out-of-memory failures. Maintain a committed seed corpus that includes the conformance vectors.
- Miri over the full unit test suite, with zero findings.
- AddressSanitizer, UndefinedBehaviorSanitizer where applicable, and ThreadSanitizer runs for the multithreaded search.
- Browser HTTP decoding tests with `Content-Encoding: br` in current Chromium, Firefox, and WebKit.
- Empty, one-byte, tiny, large (over 4 GiB), repetitive, random, and adversarial inputs.
- Tests for meta-block boundaries, every legal window size (10 to 24 bits), and inputs that cross window and meta-block size limits.
- Malformed-stream tests for the recompression path: truncated, bit-flipped, and bomb streams must be rejected within the configured limits.
- Determinism tests: identical output for the same input, seed, and budget across repeated runs, thread counts, and supported platforms (at least Linux x86-64, Linux arm64, and macOS arm64).
- Regression tests, including a compressed-size regression guard on the development corpus.

### 8.3 Conformance tests from existing projects

Reuse existing conformance and test-vector suites rather than writing new ones from scratch, pinned by commit and with licenses recorded:

- google/brotli: tests/testdata, the round-trip and compatibility test scripts, and the decoder test vectors.
- dropbox/rust-brotli and brotli-decompressor test data.
- andybalholm/brotli and other independent implementations' test vectors.
- Web Platform Tests that cover Brotli content encoding.
- Any RFC 7932 example streams and published malformed-stream collections (including OSS-Fuzz regression inputs where available).

Requirements: every valid vector decodes to its expected output with krapfli's decode path, every invalid vector is rejected, and every valid vector's decoded content round-trips through krapfli's encoder at every effort preset and is accepted by all cross-validation decoders. The pass rate must be 100%. A skipped vector requires a written reason.

### 8.4 Static checks

All of the following must pass with zero warnings in CI:

- Formatting: `cargo fmt --all -- --check` with a committed rustfmt.toml.
- Compiler: `#![deny(warnings)]` in CI, plus `missing_docs`, `unreachable_pub`, `unused_must_use`, `rust_2018_idioms`, and `#![forbid(unsafe_code)]`.
- Linting: `cargo clippy --all-targets --all-features -- -D warnings` with `clippy::all`, `clippy::pedantic`, and `clippy::cargo` enabled, plus the restriction lints named under Security requirements. Each `#[allow]` must be narrowly scoped and carry a reason.
- Complexity: cognitive complexity at most 15 per function (`clippy::cognitive_complexity`), at most 80 lines per function (`clippy::too_many_lines`), at most 5 arguments per function (`clippy::too_many_arguments`), at most 4 levels of nesting (`clippy::excessive_nesting`), and at most 600 lines per source file. Exemptions for hot loops require a comment explaining why splitting would hurt, and they count against a fixed exemption budget of at most 10 functions.
- Documentation: `cargo doc` with `-D warnings`, doc tests pass, and every public item is documented.
- Dependencies: `cargo deny check`, `cargo audit`, and an unused-dependency check (cargo-machete or cargo-udeps).
- Unsafe inventory: cargo-geiger reports zero unsafe in krapfli crates and the unsafe count in dependencies is tracked.
- API stability: cargo-semver-checks once a public API exists.
- Lean: proofs build with no `sorry`, and Lean linting passes.
- Python benchmark tooling: `ruff format --check`, `ruff check`, and a type check (mypy or pyright in strict mode).
- Repository hygiene: spell check (typos), no committed secrets, and license headers or SPDX identifiers where required.
- Builds are warning-free on stable Rust for all supported targets, and the MSRV build is tested.

### 8.5 Decoder-side behavior

Validate that decoder memory and throughput remain reasonable.

Different valid Brotli encodings can have different decompression performance. Do not assume that standards compliance guarantees unchanged decoding speed.

## Phase 9: Evaluate success

The initial research targets, relative to unmodified Google Brotli quality 11, are:

- 1% smaller: proof of concept.
- 3% smaller: meaningful success.
- 5% smaller: strong success.
- 8% or more smaller: exceptional success.

These are aspirational targets, not predictions.

Measure gains against both default quality 11 and the best tuned upstream baseline. Report results on held-out evaluation data.

As an initial secondary target, aim to avoid more than a 10% aggregate decompression throughput regression when using the same reference decoder and comparable window settings.

Keep the baseline encoding as a fallback so that optimization never produces a larger result than that baseline.

Report the Pareto frontier of compressed size versus:

- Compression CPU time.
- Compression peak memory.
- Decompression throughput.
- Decompression memory.

If the best achievable improvement is small, report that honestly. A negative research result is preferable to an unsupported claim.

## Development methodology

Work as a compression researcher and systems engineer, not merely as an application developer.

For each experiment:

1. State the hypothesis.
2. Explain the relevant encoder behavior.
3. Implement the smallest isolated change.
4. Run correctness tests.
5. Run representative benchmarks.
6. Analyze the results.
7. Retain, revise, or reject the change based on evidence.

Maintain an docs/development/EXPERIMENTS.md research log, including unsuccessful experiments.

Use version control commits that isolate independent changes and make results reproducible.

Avoid prematurely building elaborate packaging or user interfaces. First demonstrate that the actual compression algorithm can outperform the reference implementation. The quality gates in Phase 8 are not optional infrastructure: set up formatting, linting, coverage, and fuzzing from the first commit, and add proofs alongside the code they cover rather than at the end.

## Deliverables

- Working experimental Brotli encoder in Rust, named krapfli.
- Reproducible benchmark suite.
- Comprehensive automated tests.
- Prior-art analysis.
- Encoder architecture analysis.
- Research and experiment log.
- Benchmark reports.
- README explaining the project's purpose, limitations, installation, and usage.
- Clear documentation of what was ported, reused, or changed relative to upstream Brotli and other projects (THIRD_PARTY_NOTICES.md).
- Security analysis and threat model (docs/development/SECURITY_ANALYSIS.md, SECURITY.md).
- Lean 4 specifications and proofs checked by Anneal, with docs/development/VERIFICATION.md and the committed receipt.
- Survey of recent mathematical and algorithmic advances (docs/development/MATH_SURVEY.md).
- CI configuration that enforces every gate in Phase 8.

Begin by investigating prior art (including the security history, Anneal, and the mathematical survey), building the reference encoder, establishing the benchmark framework, and identifying promising optimization opportunities.

Then implement and measure the first experiments. Do not stop after writing a design document. The objective is a functioning, empirically evaluated compressor.

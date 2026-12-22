# Quality baseline (December 11, 2026)

> **Status.** Sections 1, 2, and 5 were measured on December 11, 2026 on a tree that has changed a
> great deal since (the CLI overhaul, two performance rounds, and many new tests). Treat them as
> history: re-run `scripts/check.sh` and `scripts/coverage.sh` for current numbers. Section 3 has
> newer runs (December 12 and 13, 2026) that supersede its own older sample table. Sections 4, 6,
> and 7 were not re-measured here.

Measured state of the quality gates before any effort to reach the docs/development/PROJECT_REQUIREMENTS.md
thresholds. Nothing here is a target. The source tree was changing while these numbers were
taken (other work was in progress in crates/krapfli and crates/krapfli-opt), so treat them as a
snapshot, not a release measurement.

Environment: macOS arm64, rustc/cargo 1.100.1 (pinned), cargo-llvm-cov, cargo-mutants 27.1.0,
cargo-deny 0.22.3, cargo-audit 0.23.0, typos 1.53.0, cargo-machete 0.10.1. All runs used at most
3 CPU cores and a private target directory:

```sh
export PATH="$HOME/.cargo/bin:$PATH"          # rustup proxies first; Homebrew cargo cannot use +nightly
export CARGO_TARGET_DIR=/path/to/scratch/qa-target
export CARGO_BUILD_JOBS=3 RUST_TEST_THREADS=3
export KRAPFLI_REF_FILTER=alice               # narrows the krapfli reference test matrix (see below)
```

`KRAPFLI_REF_FILTER=alice` restricts the slow reference test matrix in crates/krapfli to the
alice29 input. Coverage of the reference-comparison code paths is therefore a lower bound; a CI run
without the filter will report equal or higher numbers.

## 1. Gate script (`scripts/check.sh`)

*Measured December 11, 2026; superseded. fmt and clippy were failing in that snapshot and have been fixed since.*

Command: `KRAPFLI_REF_FILTER=alice scripts/check.sh` (last full run, 2.5 minutes with warm caches)

| Step | Result | Detail |
| :--- | :--- | :--- |
| fmt | FAIL | rustfmt diffs in crates/krapfli (src/encode/code_table.rs, encode/context_map.rs, encode/context_map/relabel.rs, encode/plan.rs, lib.rs, prefix/optimize.rs, prefix/rle.rs) and crates/krapfli-opt (src/entropy/cluster.rs, engine.rs, split.rs), plus crates/krapfli-opt/examples/reser_eval.rs |
| clippy | FAIL | 13 errors in `krapfli` (lib), all in files being edited: 10 `clippy::excessive_nesting` and 1 `cognitive_complexity (20/15)` in prefix/rle.rs and prefix/optimize.rs, 1 `excessive_nesting` in encode/context_map/runs.rs, `useless_conversion` in encode/context_map.rs:157, `assert!` on emptiness in encode/context_map/relabel.rs:61. An earlier run in the same session failed only on `unwrap_used` in crates/krapfli-opt/examples/meta_eval.rs (since fixed) |
| doc | PASS | `RUSTDOCFLAGS=-D warnings cargo doc --workspace --no-deps --all-features` |
| test | PASS | 150 s, with `KRAPFLI_REF_FILTER=alice` |
| deny | PASS | advisories, bans, licenses, sources all ok |
| audit | PASS | 24 crate dependencies, 1641 advisories loaded, no findings |
| typos | PASS | after adding `_typos.toml` (see section 6) |
| machete | PASS | no unused dependencies in crates/ |
| file-length | PASS | every .rs under crates/*/src is at most 600 lines |
| allows | PASS | 37 suppressions, 36 in test code, 1 outside tests (krapfli-cref `#[expect(unsafe_code, reason = ...)]`), 0 without a reason |
| canary | PASS | 18 of 18 snippets trigger their lint (29 of 29 with the proposed disallowed lists) |

Added to the gate on December 13, 2026: `cargo vet` (9 crates covered by imported audits, 17
exempted), an SPDX license line check, and in CI a gitleaks scan of the full history and ruff,
mypy, and pytest for `bench/`. cargo-geiger is a manual job in `extended.yml`; a local run on
December 13, 2026 reported no unsafe code in the krapfli crates other than `krapfli-cref`
(31 unsafe expressions of 378, the FFI calls), and unsafe code in `rustix`, `libc`, `errno`,
`signal-hook`, and `signal-hook-registry`. Still not in the gate and not measured:
cargo-semver-checks, pyright for `bench/`, sanitizers, and browser tests.

MSRV: `RUSTUP_TOOLCHAIN=1.95 cargo build --workspace --all-targets --all-features --locked`
succeeds on rustc 1.95 (installed with `rustup toolchain install 1.95 --profile minimal`). The
declared `rust-version = "1.95"` is accurate for the build. Tests were not run on 1.95.

**Full gate, December 13, 2026, 4:25 pm** (`scripts/check.sh`, unfiltered reference test matrix,
after the `krapfli-seed` merge): fmt, clippy, doc, test (1,054 s), deny, audit, vet, typos,
machete, file-length, allows, spdx, and canary all PASS.

## 2. Coverage (`cargo llvm-cov`)

**Latest run: December 22, 2026** (`scripts/coverage.sh` on a hosted Linux x86-64 runner, full
reference matrix, commit `f82b5bc`, all thresholds met).

| Scope | Lines | Regions | Functions |
| --- | --- | --- | --- |
| Workspace total | 98.17% | 96.16% | 98.64% |
| `krapfli` | 99.12% | 96.07% | 99.64% |
| `krapfli-lz` | 98.85% | 95.78% | 100% |
| `krapfli-opt` | 97.99% | 94.97% | 97.83% |
| `krapfli-seed` | 97.81% | 97.71% | 99.52% |
| `krapfli-cli` | 97.51% | 95.98% | 97.30% |
| `krapfli-cref` | 97.83% | 92.78% | 95.83% |
| `krapfli-testalloc` | 95.65% | 96.72% | 100% |
| `krapfli-verified` | 100% | 100% | 100% |

The largest gap is `crates/krapfli-cli/src/batch/plan.rs` (84.73% of lines, 20 lines).

Earlier run, kept for history:

**December 20, 2026** (`scripts/coverage.sh` on a hosted Linux x86-64 runner, full
reference matrix, all thresholds met). It was the first run that includes `krapfli-seed`.

| Scope | Lines | Regions | Functions |
| --- | --- | --- | --- |
| Workspace total | 97.51% | 95.46% | 98.33% |
| `krapfli` | 99.10% | 95.97% | 99.75% |
| `krapfli-lz` | 98.85% | 95.75% | 100% |
| `krapfli-opt` | 97.66% | 94.12% | 97.68% |
| `krapfli-seed` | 96.78% | 96.67% | 99.39% |
| `krapfli-cli` | 95.53% | 94.41% | 95.55% |
| `krapfli-cref` | 97.83% | 92.78% | 95.83% |
| `krapfli-verified` | 100% | 100% | 100% |

The largest gap is `crates/krapfli-seed/src/shared/bitstream/context_map.rs` (69.7% of lines).

Earlier run, kept for history:

**Latest run: December 13, 2026** (`WARN_ONLY=1 KRAPFLI_REF_FILTER=alice scripts/coverage.sh`,
after the security fixes and SPDX headers; it supersedes the December 11 figures below).

| Scope | Lines | Functions |
| --- | --- | --- |
| Workspace total | 97.82% (regions 95.01%) | 97.98% |
| `krapfli` | 99.10% | 99.75% |
| `krapfli-lz` | 98.85% | 100% |
| `krapfli-opt` | 97.61% | 97.67% |
| `krapfli-cli` | 95.67% | 95.54% |
| `krapfli-cref` | 97.83% | 95.83% |
| `krapfli-verified` | 100% | 100% |

The line (95%) and region (90%) thresholds are met. Function coverage and 19 critical modules
are below the original 100% goals; the lowest critical module is
`crates/krapfli/src/prefix/optimize/mod.rs` at 96.77%. By decision D-002 the enforced floors are
now 97% of functions and 96% of lines in each critical module, with 100% kept as the goal. The
largest gap is `crates/krapfli-cli/src/args/spec.rs` (33.80%, 47 lines).

*Measured December 11, 2026; superseded by later test additions. The numbers below are not current.*

Commands (the slow `output_is_deterministic_across_runs_and_thread_counts` test in krapfli-cli,
which runs `krapfli --effort 100 --threads 4` four times, did not finish after 17 minutes under
instrumentation on 3 cores and was stopped; the other 16 tests of that binary and all other test
binaries ran):

```sh
cargo llvm-cov --workspace --all-features \
  --ignore-filename-regex 'crates/krapfli-cli/src/main\.rs' --json --summary-only --output-path cov.json
# first run stopped at the slow test above, then the remaining crates were run on the same profile data:
cargo llvm-cov --no-clean --no-fail-fast -p krapfli-cref -p krapfli-lz -p krapfli-opt --all-features --summary-only
cargo llvm-cov report --ignore-filename-regex 'crates/krapfli-cli/src/main\.rs' --json --summary-only --output-path cov.json
python3 scripts/check_coverage.py cov.json --warn-only
```

`scripts/coverage.sh` is the CI form of this (it enforces the thresholds).

| Crate | Lines | Regions | Functions |
| :--- | ---: | ---: | ---: |
| krapfli | 98.41% | 94.18% | 98.84% |
| krapfli-cli | 93.68% | 90.66% | 89.39% |
| krapfli-cref | 91.04% | 82.44% | 95.24% |
| krapfli-lz | 99.03% | 94.82% | 100.00% |
| krapfli-opt | 84.15% | 80.50% | 83.77% |
| **Total** | **90.63%** (11903 of 13134) | **86.89%** (15930 of 18333) | **89.84%** (1326 of 1476) |

Thresholds: lines 95, regions 90, functions 100. All three are below target.
The new crate `krapfli-verified` appeared after the run and is not included.

Largest gaps by uncovered lines (all in krapfli-opt unless noted):

| File | Uncovered lines | Line cover | Uncovered functions | Region cover |
| :--- | ---: | ---: | ---: | ---: |
| src/meta/surgery.rs | 216 | 33.5% | 26 | 31.2% |
| src/meta/search.rs | 169 | 48.5% | 19 | 43.4% |
| src/entropy/plan.rs | 155 | 40.8% | 12 | 32.3% |
| src/pipeline.rs | 106 | 48.5% | 7 | 42.7% |
| src/meta/mod.rs | 86 | 44.2% | 5 | 39.4% |
| src/entropy/mod.rs | 82 | 77.4% | 11 | 75.2% |
| src/entropy/search.rs | 53 | 69.5% | 8 | 65.8% |
| krapfli-cli src/fsio/mod.rs | 34 | 83.3% | 8 | 72.4% |
| src/entropy/split.rs | 29 | 90.4% | 4 | 90.0% |
| krapfli-cli src/error.rs | 18 | 71.4% | | |

The first seven rows account for about 870 of the 1,231 uncovered lines workspace-wide.
They look like recently added search and pipeline code whose tests have not landed yet.

Critical modules (scripts/critical_modules.txt, required 100% lines): 18 of the listed files in
crates/krapfli are below 100%, the lowest being interpret/validate.rs (94.07%), bit_writer.rs
(95.77%), encode/symbols.rs (96.80%), transform.rs (97.20%), tables.rs (97.52%) and
encode/write.rs (97.52%). The glob list itself is a proposal and needs review.

## 3. Mutation testing (`cargo mutants`)

### Latest run (December 22, 2026)

One complete run of every crate on hosted Linux x86-64 runners through
`.github/workflows/extended.yml` (commit `f82b5bc`, 60 shards, all of which finished). It
supersedes everything below, which is kept as history. Timeouts count as caught.

| Crate | Mutants | Caught | Missed | Timeout | Unviable | Score |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| krapfli | 1,545 | 1,407 | 0 | 5 | 133 | 100% |
| krapfli-lz | 197 | 167 | 0 | 3 | 27 | 100% |
| krapfli-verified | 290 | 281 | 0 | 3 | 6 | 100% |
| krapfli-seed | 2,715 | 2,406 | 1 | 94 | 214 | 99.96% |
| krapfli-cli | 1,019 | 868 | 7 | 4 | 140 | 99.20% |
| krapfli-opt | 2,345 | 2,091 | 19 | 47 | 188 | 99.12% |
| All crates | 8,111 | 7,220 | 27 | 156 | 708 | 99.64% |
| Critical modules (`scripts/critical_modules.txt`) | 1,329 | 1,226 | 0 | 5 | 98 | 100% |

Both thresholds (90% overall, 95% in critical modules) are met.

What these numbers do and do not cover:

- 274 mutants are excluded in `.cargo/mutants.toml` and are not in the table. Each entry is
  pinned to a line and column with a reason. Each was first shown to survive by a targeted
  run and then judged equivalent by an independent review of the code; the method and the
  rejected claims are in `docs/development/EXPERIMENTS.md`, E-015. Some are equivalent for the
  output bytes only and still change speed or memory use.
- The 27 survivors are not excluded. Six are "delete field" mutants, which an exclusion
  cannot name. Three are in `builtin_seeds` in `crates/krapfli-encoder/src/seeds.rs`, in code that
  is only compiled without the `seed` feature; the run uses `--all-features`, and an existing
  test catches them under `--no-default-features`. The rest are mostly comparison boundaries
  in the `krapfli-opt` search code and two error paths that need a test hook (thread spawn
  failure in `entropy/pool.rs`, and the `AlreadyExists` guard in `fsio/output.rs`).
- The shards for the smaller crates run with `KRAPFLI_REF_FILTER=alice`, which shortens the
  reference tests, and every shard caps its address space at 12 GiB so that a mutant with a
  runaway allocation fails instead of stopping the runner.
- Two tests of `Dir::entries` in `krapfli-cli` depend on a race, so three mutants there are
  caught with high probability, not with certainty.
- `krapfli-testalloc` (7 mutants, a test-only allocator) and `krapfli-cref` (the C reference
  used in tests) are not mutation tested.

### Earlier runs (December 12 and 13, 2026)

These supersede the sample table further down, which is kept as history. Command per crate, on an
otherwise idle 10-core machine unless noted:

```sh
export CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 KRAPFLI_REF_FILTER=alice
cargo mutants --package CRATE -j 8 --no-shuffle --timeout-multiplier 3 --output out-CRATE
python3 scripts/check_mutants.py out-*/mutants.out/outcomes.json --warn-only --list-missed
```

| Crate | State of the run | Mutants | Caught | Missed | Timeout | Unviable | Score (timeouts as caught) |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| krapfli-cli | complete, idle machine, after the CLI overhaul and the new tests | 877 | 715 | 56 | 3 | 103 | 92.76% |
| krapfli | complete, idle machine, after the new tests | 1,541 | 1,378 | 25 | 12 | 126 | 98.23% |
| krapfli-lz | complete, idle machine, after the new tests | 192 | 155 | 3 | 8 | 26 | 98.19% |
| krapfli-opt | partial: 128 of 2,320 mutants, idle machine; stopped by the host for low memory | 128 | 85 | 18 | 0 | 25 | 82.52% of those tested |
| krapfli-opt, seven most changed files (December 13, 2026, after the memory limit fix) | 528 | 380 | 97 | 9 | 42 | 80.04% |
| krapfli (earlier) | complete, loaded machine, before the new tests | 1,541 | 1,105 | 299 | 11 | 126 | 78.87% |

Targeted `krapfli-opt` run by file (caught including timeouts, missed, score): `dict/table.rs`
9, 0, 100%; `dict/shape.rs` 84, 8, 91.3%; `parse/model.rs` 158, 23, 87.3%; `parse/dp.rs` 52, 9,
85.2%; `budget.rs` 38, 10, 79.2%; `entropy/mod.rs` 28, 23, 54.9%; `parse/mod.rs` 20, 24, 45.5%.
This is below the 90% goal. Most survivors change how good the search result is, not whether it
is valid: effort tier selection, the candidate acceptance comparisons in `search`, segment
sizing, cost model terms, and the perturbation hash. The tests check that outputs decode and are
never larger than the seed, which every such mutant still satisfies. Killing them needs tests
that pin exact output sizes for fixed inputs per effort tier, as `serialize_pins.rs` does for
the serializer. Two survivors deserve attention first because they are not about quality:
`build_match_table_capped` replaced by `Ok(None)` and `resolve_threads` replaced by 0 or 1.

Follow-up the same day: pinned-output tests and unit tests of the pure helpers were added for
these files (`crates/krapfli-opt/tests/optimizer_pins.rs`, `src/parse/pin_tests.rs`,
`src/parse/model_tests.rs`, and others). Reruns of the previously missed mutants give, as
caught and missed: `parse/mod.rs` 43, 1; `entropy/mod.rs` 48, 3; `budget.rs` 48, 0;
`parse/dp.rs` 59, 2; `parse/model.rs` 179, 2; `dict/shape.rs` 89, 3; `dict/table.rs` 9, 0. That
is 475 caught and 11 missed, 97.7%, including both survivors named above. These figures merge
several partial reruns with the earlier full run; they are not one clean run. The 11 remaining
survivors were each judged equivalent by the test author with a stated reason and are not yet
excluded in `.cargo/mutants.toml`.

Notes:

- krapfli-opt has no complete run. A run on December 12 was stopped after about 9.5 hours on an
  overloaded machine (about 400 load-induced timeouts, so no score). Two runs on December 13 were
  stopped by the host when system memory ran low, the second after 128 mutants. The early sample
  (82.52%) is below the 90% threshold; its survivors are in `entropy/mod.rs` and `budget.rs`. Run the
  crate through `.github/workflows/extended.yml`, or locally with fewer jobs.
- Tests added on December 12 and 13 target the survivors of the earlier krapfli and krapfli-cli runs.
  The sub-agents that wrote them judged 25 krapfli survivors and about 20 krapfli-cli survivors to
  be equivalent mutants; their reasons are in the merge history (`f178998`, `477a50f`) and have not
  been turned into reviewed exclusions in `.cargo/mutants.toml`.
- The 56 krapfli-cli survivors are concentrated in the new batch and JSON reporting code
  (`batch/mod.rs` 10, `batch/records.rs` 8), `fsio/mod.rs` (6), `error.rs` (4), and `seeds.rs` (4).
- Combined over the three complete runs (krapfli, krapfli-lz, krapfli-cli): 96.43% overall
  (2,248 caught, 84 missed, 23 timeouts) and 97.98% in the critical modules of
  `scripts/critical_modules.txt` (1,202 caught, 25 missed, 11 timeouts). Both are above the
  thresholds (90% and 95%). krapfli-opt is not included.

### Earlier samples (December 11, 2026)

Commands (jobs 3, one cargo job and one test thread per mutant to stay within 3 cores):

```sh
export CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 KRAPFLI_REF_FILTER=alice
cargo mutants --package krapfli-lz -j 3 --no-shuffle --timeout-multiplier 3 --output out-lz
cargo mutants --package krapfli --file crates/krapfli/src/bit_reader.rs \
  --file crates/krapfli/src/bit_writer.rs -j 3 --no-shuffle --timeout-multiplier 3 --output out-bitio
cargo mutants --package krapfli --shard K/16 -j 3 --no-shuffle --timeout-multiplier 3 --output out-core-K   # K = 0, 1, 3
python3 scripts/check_mutants.py out-*/mutants.out/outcomes.json --warn-only --list-missed
```

| Sample | Mutants | Caught | Missed | Timeout | Unviable | Score (timeouts as caught) | Wall time |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| krapfli-lz, full package | 159 | 123 | 13 | 5 | 18 | 90.78% | 2 min |
| krapfli bit I/O (bit_reader.rs, bit_writer.rs) | 90 | 82 | 7 | 1 | 0 | 92.22% | 2.5 min |
| krapfli, shards 0, 1, 3 of 16 (263 of about 1,296) | 263 | 240 | 9 | 1 | 13 | 96.40% | 9 min |

The remaining 13 shards of krapfli and all of krapfli-opt (1,624 mutants) were not run: a full
krapfli run advanced at about 3 mutants per minute at the start (39 in 12 minutes) and was stopped,
and shards 2 and 4 to 15 failed to build because the tree was mid-edit (`RunCoster::sequence`
missing in crates/krapfli/src/prefix/optimize.rs). Rerun them when the tree compiles.
Thresholds: 90% overall, 95% in critical modules. The bit I/O sample (92.22%) is below the critical
threshold; krapfli-lz is just above the overall threshold, with an unfavorable margin
(without counting timeouts as caught it is 90.4%).

Missed mutants, krapfli-lz:

```
crates/krapfli-lz/src/compare.rs:12:5: replace word_at -> Option<u64> with None
crates/krapfli-lz/src/config.rs:6:43: replace - with +
crates/krapfli-lz/src/config.rs:6:43: replace - with /
crates/krapfli-lz/src/config.rs:74:13: delete field depth from struct Self expression in Config::practical
crates/krapfli-lz/src/config.rs:83:30: replace && with || in Config::is_exact
crates/krapfli-lz/src/finder.rs:102:9: replace MatchFinder<'a>::config -> &Config with Box::leak(Box::new(Default::default()))
crates/krapfli-lz/src/finder.rs:108:9: replace MatchFinder<'a>::heap_bytes -> usize with 1
crates/krapfli-lz/src/finder.rs:44:55: replace > with >= in append_frontier
crates/krapfli-lz/src/search.rs:205:9: replace Index::heap_bytes -> usize with 1
crates/krapfli-lz/src/search.rs:269:39: replace < with <= in Index::step
crates/krapfli-lz/src/search.rs:278:61: replace < with <= in Index::step
crates/krapfli-lz/src/search.rs:278:61: replace < with > in Index::step
crates/krapfli-lz/src/table.rs:91:9: replace MatchTable::heap_bytes -> usize with 1
```

Missed mutants, krapfli (shards 0, 1, 3; the bit I/O run found the same bit_reader and bit_writer survivors):

```
crates/krapfli/src/bit_reader.rs:56:23: replace < with <= in BitReader<'a>::peek
crates/krapfli/src/bit_reader.rs:68:23: replace < with <= in BitReader<'a>::consume
crates/krapfli/src/bit_reader.rs:68:23: replace < with == in BitReader<'a>::consume
crates/krapfli/src/bit_reader.rs:68:23: replace < with > in BitReader<'a>::consume
crates/krapfli/src/bit_reader.rs:85:22: replace < with > in BitReader<'a>::read
crates/krapfli/src/bit_reader.rs:85:26: replace || with && in BitReader<'a>::read
crates/krapfli/src/bit_writer.rs:64:9: replace BitSink::put_bytes with ()
crates/krapfli/src/context.rs:63:22: replace | with ^ in literal_context
crates/krapfli/src/distance.rs:109:23: replace || with && in DistanceParams::encode
```

Most krapfli-lz survivors are `heap_bytes` accounting and configuration arithmetic, which tests do
not assert on; the `step` and `append_frontier` boundary mutants may be equivalent or may need a
targeted tie-breaking test. The bit_reader survivors are all bounds comparisons in the checked
read path (`<` against `<=`, `==`, `>`), meaning no test hits the exact end-of-input boundary; those
are real gaps in a critical module.

## 4. Supply chain

`cargo deny check` passes with the new deny.toml (no advisories, bans, license, or source findings;
unmatched license allowances are silenced with `unused-allowed-license = "allow"`).
`cargo audit` reports no findings. The dependency tree is small: proptest (dev only) and its
transitive crates, `cc` (build dependency of krapfli-cref), and `libc`, `rand`, `getrandom`,
`chacha20` and friends via proptest. Every license in the tree is MIT or Apache-2.0 compatible.
fuzz/Cargo.lock (cargo-fuzz and libfuzzer-sys) was not audited by this baseline.

## 5. Other checks run while building the gate

*Measured December 11, 2026; the fuzz bullet below was corrected afterwards.*

* Spell check: 77 findings before configuration, all in vendored or generated data (the Brotli
  dictionary) or domain identifiers (`lits`, `nd`, `ECT`, `hge`, `caf`, `ful`); handled in `_typos.toml`.
* Miri (nightly, `-Zmiri-strict-provenance -Zmiri-disable-isolation`): `cargo miri test -p krapfli-lz --lib`
  passes, 17 tests in 196 s, no findings. Integration tests that use large inputs (for example
  krapfli-lz tests/edge.rs periodic_patterns) did not finish in 8 minutes, so CI runs `--lib` only.
  krapfli and krapfli-opt unit tests were not timed under Miri.
* Fuzz: see the subsection below.

### Fuzzing (measured December 13, 2026)

`.github/workflows/ci.yml` runs a 60 second smoke per target on pull requests;
`.github/workflows/extended.yml` runs each target for 600 seconds by default, only when started by
hand. Both go through `fuzz/run_target.sh`, which passes the writable corpus `fuzz/corpus/<target>`
(git-ignored), the committed seeds `fuzz/seeds/<target>` as a second, read-only corpus directory,
and a per-target `-max_len` (decode and diff_ref 65,536; roundtrip and ir_mutate 16,384;
gen_stream and ir_build 4,096; seed_diff 2,050). All runs use `cargo fuzz run -O -a` (address
sanitizer, debug assertions) on an Apple silicon laptop, one core per target.

Why `ir_build` was too slow. On December 13, 2026 a 5 minute run only replayed its 2,159-input
corpus: 2,160 executions in 2,963 seconds (about 1.4 s per input, 0.7 exec/s), peak RSS about
2 GB, six `slow-unit` artifacts (8 to 33 s each), no crash. The cost was in the target, not in one
library bug:

* Every input was serialized under 3 option sets in each of 2 rounds, plus
  `assert_strongest_not_larger` (two more serializations, one at `CodeEffort::Search`). Each
  serialization was followed by `stream_bits` and one `meta_block_cost` per meta-block, and each of
  those repeats the whole encoding plan: about 24 planning passes per input.
* `CodeEffort::Search` (the header-aware code search) is one to two orders of magnitude slower than
  `Fast` and its cost follows the number of block types and trees, not the output size. The
  artifact `slow-unit-f0c5ec2e...` (3,800 bytes, now `fuzz/seeds/ir_build/f0c5ec2e4c9fd01a6834f0973f08ee8b71f26caa`)
  decodes to 260 bytes but takes about 0.9 s per `Search` serialization in the fuzz build, with 256
  block types in each of two meta-blocks. Profile: 62 percent of samples in
  `context_map::refine` and `context_map::runs::run_table`.
* Inputs up to 8,192 bytes could decode to 16 MB, and the reference decoder buffer was allocated at
  the 8 MB cap on every call.
* Instrumentation overhead: with sanitizer coverage, ASan, and debug assertions the same code runs
  roughly 5 to 10 times slower than a plain release build. That is the price of the `-a` runs and is
  kept.

What changed, by target (all in `fuzz/`; the library is untouched):

* `ir_build`: returns early above 4,096 input bytes; decoded size capped at 256 KiB (was 16 MB);
  one pass over a small option set instead of two rounds (`quick_options_for`: `Fast` with
  `keep_codes` false, which writes the codes that are then adopted, `Fast` with `keep_codes` true,
  so the kept-codes path is still checked, one rotating `Fast` or `Exact` combination for half of
  the inputs); `Search` only on streams with at most 16 block types per kind, a decoded size of at
  most 64 KiB, and about one input in 32; `stream_bits` and `meta_block_cost` checks on one input in
  8; `assert_strongest_not_larger` on one input in 16 under the same `Search` conditions; streams
  with more than 2,048 context map entries get only the two baseline option sets; the reference
  decoder buffer is sized to the expected output. Coverage targets are kept: the code classes the
  generator reaches (256 block types and trees, all context modes, NPOSTFIX and NDIRECT extremes,
  every transform, cache codes, long copies and inserts) are all still generated.
* `roundtrip` and `ir_mutate`: the same option, cap, and deep-check changes (`options_for_stream`),
  input limit 16,384 bytes, decoded size cap 1 MiB.
* `seed_diff`: input cap 2 KiB (was 64 KiB). About 90 percent of its time is the Rust quality 10 and
  11 encoder under instrumentation (`histogram_combine`, `population_cost`); at 2 KiB coverage is
  the same as at 4 KiB (4,979 edges at 2 KiB in a 40 second run against 4,970 at 4 KiB in 60 seconds) and speed doubles.
* `decode`, `diff_ref`, `gen_stream`: no code change (already fast); they now take the seeds and
  `-max_len` through `run_target.sh`.

Executions per second, 60 second runs. "Before" used the large local corpora (860 to 3,850 inputs
each) on the unchanged targets; "after" starts from the committed seeds only, as CI does.

| Target | Before (exec/s) | After (exec/s) | After: cov / ft / corpus | Seeds (files, bytes) |
| :--- | ---: | ---: | :--- | ---: |
| decode | 395 | 785 | 2,051 / 6,086 / 516 | 189, 236 KB |
| diff_ref | 755 | 825 | 1,722 / 6,104 / 553 | 192, 269 KB |
| gen_stream | 1,532 | 2,437 | 3,339 / 15,320 / 1,221 | 200, 7 KB |
| ir_build | 0.7 | 144 | 7,358 / 37,180 / 1,153 | 200, 35 KB |
| ir_mutate | about 26 (replaying its corpus, 1.7 GB RSS) | 709 | 7,807 / 36,918 / 1,629 | 199, 60 KB |
| roundtrip | 73 at 512 inputs, then under 2 (did not reach 1,024 inputs in 5.5 minutes) | 1,319 | 6,657 / 30,603 / 964 | 186, 67 KB |
| seed_diff | 53 | 135 | 4,945 / 21,614 / 1,077 | 197, 69 KB |

The decode, diff_ref, and gen_stream "before" rates differ from "after" because of the corpora
(larger inputs before), not because of code changes.

Five minute `ir_build` run (corpus minimized with the faster target, 451 files, started from
`cmin`): 45,911 executions, 152 exec/s, cov 7,433, ft 42,193, corpus grew to 2,330 inputs, peak RSS
1.4 GB, no crash, no `slow-unit`. Slowest single input over 2,325 corpus files: 459 ms (process
wall time, uncontended). The four original artifacts that fit under 4,096 bytes are kept as
regression seeds in `fuzz/seeds/ir_build/` and now take 7 to 27 ms each. The two larger artifacts
(`slow-unit-37467d9b...`, 6,026 bytes, 33 s with the old target, and `slow-unit-cc56101e...`,
4,481 bytes) are above the new size cap and stay in the git-ignored `fuzz/artifacts/ir_build/`.

Possible library performance issue, not fixed here: encoding a context map under `Exact` costs
about 0.6 microseconds per entry in a plain release build (10 ms for a 16,384-entry map, which 256
literal block types produce) and `Search` about 24 ms for the same map. The `run_table` dynamic
program is rerun for every variant and round, and (from reading the code) `Work::charge` counts one
unit per map value per round while `run_table` does work proportional to the longest zero run times
the run-length symbol count. Scaling probes in a plain release build showed linear growth in map size, not super-linear
growth, so this is a constant-factor and budget-accounting question; the 0.9 s per serialization of
the artifact above was measured only in the instrumented fuzz build and was not isolated in a plain
release build.

Seeds. `fuzz/seeds/<target>/` holds at most 200 files and under 300 KB per target (about 743 KB in all),
chosen by `fuzz/select_seeds.py` (greedy edge coverage over the local corpora, with required inputs
copied first). The decoder-side targets (decode, diff_ref, roundtrip) include every
`tests/conformance/google-brotli/*.compressed*` file under 64 KiB (40 files; 36 of them also fit
under roundtrip's and ir_mutate's 16 KiB limit, and ir_mutate gets them with its 2 byte length
header). seed_diff holds the previous six seeds and 2 KiB prefixes of the conformance originals with
configuration bytes. The seeds cover 86 to 98 percent of the code edges that the full local corpora cover (ir_build 94,
seed_diff 97, roundtrip 92, ir_mutate 87, decode 86, gen_stream 86, diff_ref 85). Regenerate with `fuzz/select_seeds.py` (see its header).

## 6. Reproduce

```sh
scripts/check.sh                      # whole gate; SKIP_<STEP>=1 or ONLY="fmt clippy" to select
scripts/coverage.sh                   # coverage with thresholds; WARN_ONLY=1 to measure only
python3 scripts/check_mutants.py mutants.out/outcomes.json --warn-only --list-missed
python3 scripts/lint_canary.py
```

## 7. Clippy disallowed lists

The lists are applied: `disallowed-methods` and `disallowed-macros` in `clippy.toml`, denied through
`all = "deny"` in `[workspace.lints.clippy]`. The table below is the December 11, 2026 measurement
made before the migration: the number of existing call sites each entry would flag, measured by
running clippy with the list in a scratch copy of the workspace.
`--lib --bins` is the non-test count (what a gate over library and binary targets would see);
`--all-targets` also counts tests, examples, and benches. Totals: 145 non-test, 394 all targets.

| Entry | krapfli | krapfli-cli | krapfli-cref | krapfli-lz | krapfli-opt | Non-test total | All-targets total |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `vec!` macro | 16 | 10 | 0 | 0 | 58 | 84 | 295 |
| `Vec::with_capacity` | 6 | 0 | 1 | 0 | 12 | 19 | 24 |
| `Iterator::sum` | 1 | 0 | 0 | 0 | 6 | 7 | 12 |
| `slice::copy_from_slice` | 1 | 0 | 0 | 0 | 5 | 6 | 6 |
| `slice::chunks` | 0 | 1 | 1 | 0 | 3 | 5 | 5 |
| `slice::chunks_exact` | 0 | 0 | 0 | 0 | 4 | 4 | 4 |
| `slice::chunks_exact_mut` | 0 | 0 | 0 | 0 | 4 | 4 | 4 |
| `slice::rotate_right` | 2 | 0 | 0 | 0 | 1 | 3 | 3 |
| `slice::sort_unstable_by` | 0 | 0 | 0 | 0 | 3 | 3 | 3 |
| `usize::div_ceil` | 0 | 0 | 0 | 0 | 3 | 3 | 3 |
| `u64::div_ceil` | 2 | 0 | 0 | 0 | 0 | 2 | 3 |
| `slice::sort_by` | 0 | 0 | 0 | 0 | 2 | 2 | 2 |
| `debug_assert!` | 0 | 0 | 0 | 0 | 1 | 1 | 1 |
| `thread::Scope::spawn` | 0 | 0 | 0 | 0 | 1 | 1 | 2 |
| `Vec::insert` | 0 | 0 | 0 | 0 | 1 | 1 | 2 |

Test-only (all-targets minus non-test): `slice::concat` 4, `slice::windows` 4, `env::args` 4,
`thread::spawn` 3, `slice::repeat` 2, `Iterator::step_by` 2, and one each of `slice::join`,
`RefCell::borrow`, `RefCell::borrow_mut`, `str::repeat`, `u32::from_str_radix`, `u32::ilog2`. The 15 non-test entries
add up to 145 sites. None of the other entries in the proposed file flag anything today.
By crate (non-test): krapfli-opt 104, krapfli 28, krapfli-cli 11, krapfli-cref 2, krapfli-lz 0.

Final state (December 12, 2026): every entry is applied in `clippy.toml` and
`cargo clippy --workspace --all-targets -- -D warnings` passes with it. Each crate's non-test code
goes through its `src/checked.rs` (krapfli, krapfli-cli, krapfli-cref, krapfli-lz, krapfli-opt;
krapfli-verified has no call sites): fallible allocation (`try_reserve_exact`, reported as the
crate's allocation error), checked sums and division, chunk helpers that cannot see a zero size,
and total-order sorts. A disallowed call that remains lives in `checked.rs` only, behind a check
that rules out its panic condition, with the reason in its `#[allow]`. krapfli-opt was migrated
last: 116 non-test sites (118 clippy diagnostics, `--lib`) became 10 narrowly allowed calls in
crates/krapfli-opt/src/checked.rs (`copy_from_slice`, `Vec::insert`, `rotate_right`, the four
chunk methods, `step_by`, `sort_by`, `sort_unstable_by`, each behind its guard); the worker pool now
uses `thread::Builder::spawn_scoped` (a refused thread is an error, or fewer workers), and the
`debug_assert!` that was always true was dropped. Test modules, integration tests, and examples
that existed at that date carry a reasoned file-level or module-level
`#[allow(clippy::disallowed_methods, clippy::disallowed_macros, reason = "...")]`; the output of the
optimizer is byte-identical before and after. New examples must carry the same allow or use the
`checked` helpers.

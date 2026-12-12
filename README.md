# krapfli

krapfli is an ultra-high-effort Brotli encoder written in Rust. It spends far more CPU time
than `brotli -q 11` to produce a smaller file, and its output is a standard RFC 7932 stream
that every existing Brotli decoder (browsers, `brotli -d`, Node, CDNs) reads unchanged. It is
to Brotli what Zopfli is to Deflate.

It is meant for assets that are compressed once and served many times: fonts, JavaScript and
CSS bundles, WebAssembly, static JSON.

## Status

Experimental. The encoder works, is deterministic, and has never produced a stream larger
than stock `brotli -q 11` in any benchmark run. See [Results](#results) for measured savings
and [Limitations](#limitations) for what is not done.

## How it works

1. The unmodified Google C encoder (vendored, pinned to v1.2.1) produces quality 11 streams
   at one or more window sizes. These are the seeds.
2. Each seed is parsed into an intermediate representation of the Brotli format: meta-blocks,
   insert-and-copy commands, block splits, context maps, and prefix codes.
3. Optimizers rewrite that representation. Every decision is scored in exact serialized bits,
   not estimated entropy:
   - an optimal LZ77 reparse (forward dynamic program over literals, copies, distance cache
     states, and static dictionary references),
   - a block-split, context-map, context-mode, and distance-parameter search,
   - meta-block merging and splitting, and window size reduction,
   - a header-aware prefix code search at serialization time.
4. Each candidate is decoded by krapfli's own Rust decoder and compared with the input
   before it can be chosen. The smallest verified candidate is written. If nothing beats the seed, the
   seed is written, which is why the output is never larger than the baseline.

The design decision and the experiments behind it are recorded in `EXPERIMENTS.md`.

## Build

Requires the Rust toolchain pinned in `rust-toolchain.toml` and a C compiler (for the
vendored reference encoder).

```sh
cargo build --release -p krapfli-cli
./target/release/krapfli --help
```

## Usage

```sh
krapfli app.js                      # writes app.js.br at the default effort (10)
krapfli --effort 1 -o out.br app.js # fastest preset
krapfli --effort 100 app.js         # slower, slightly smaller
krapfli --recompress old.br -o new.br   # shrink an existing Brotli stream
krapfli -c app.js > app.js.br       # write to standard output
```

Useful options:

| Option | Meaning |
| --- | --- |
| `--effort N` | Presets 1, 5, 10, 100, 1000. A higher preset is never larger than a lower one. |
| `--threads N` | Worker threads. Output does not depend on the thread count. |
| `--time-limit SECS` | Stop starting new work after this long and keep the best verified result. |
| `--memory-limit SZ` | Memory budget such as `512M` or `2G`. |
| `--lgwin N` | Largest window exponent to use, 10 to 24. |
| `--seed N` | Seed for randomized decisions. Output is deterministic for a given seed. |
| `--stats-json PATH` | Machine-readable statistics, including which baselines were candidates. |

Guarantees, as printed by `krapfli --help`:

- The output decodes to the input.
- The output is never larger than stock `brotli -q 11`. With `--recompress`, it is never
  larger than the input stream.
- From effort 2 the output is also never larger than the reference library default
  (quality 11, window 22).
- Output is deterministic for a given `--seed` and independent of `--threads`, except under
  `--time-limit`.
- An interrupted run never leaves a partial output file.

## Results

Measured against stock `brotli -q 11` (v1.2.1) on an Apple Silicon laptop. "Dev" is a
105-file development corpus. "Held-out" is 72 files that were never used for tuning. Savings
are relative to the stock output size. CPU cost is relative to stock `brotli -q 11`.

| Split | Effort | Aggregate saving | Median saving | CPU cost |
| --- | ---: | ---: | ---: | ---: |
| Dev, all files | 1 | 2.43% | 1.54% | 4.8x |
| Dev, all files | 5 | 3.20% | 1.99% | 13.0x |
| Dev, files up to 4 MB | 10 | 2.74% | 2.34% | 46.4x |
| Held-out, all files | 1 | 2.80% | 1.42% | 4.3x |
| Held-out, all files | 5 | 3.86% | 1.82% | 12.3x |
| Held-out, files up to 4 MB | 10 | 8.51% | 1.98% | 42.0x |

These numbers are from experiment E-006 in `EXPERIMENTS.md`. In those runs there were zero
failures, zero files larger than stock, and no file grew when the effort was raised. The
held-out aggregate at effort 10 is dominated by a few highly compressible files, so the
median is the better summary. Effort 5 is the best trade for most uses: effort 10 adds a
few tenths of a point of median at most, for more than three times the CPU.

The original goal was a 3% median saving. The measured ceiling for this architecture is
about 2.2% to 2.4% median (E-004 and E-005), because Brotli's quality 11 encoder is already
close to the best that the format allows for a fixed set of matches. Savings vary by file
type: some structured files gain more than 5%, and already-dense files gain well under 1%.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/krapfli` | Core library: bit reader and writer, decoder, intermediate representation, serializer, prefix codes. |
| `crates/krapfli-lz` | Match finding, including static dictionary matches. |
| `crates/krapfli-opt` | Optimizers: parse, entropy, meta-block, effort tiers, budgets. |
| `crates/krapfli-cli` | The `krapfli` command. |
| `crates/krapfli-cref` | Safe wrapper around the unmodified Google C encoder. The only crate that may use `unsafe`. |
| `crates/krapfli-verified` | Small functions proven correct in Lean through Anneal. |
| `verification/` | Lean specifications, proofs, and the container script that checks them. |
| `fuzz/` | libFuzzer targets. |
| `bench/` | Benchmark harness, encoder definitions, results. |
| `scripts/` | Quality gate (`check.sh`), coverage, mutation, and upstream fetch scripts. |

## Safety and verification

- Every crate except `krapfli-cref` is `#![forbid(unsafe_code)]`.
- Lints deny indexing, unchecked arithmetic, `as` conversions, `unwrap`, `expect`, and panics.
  Allocation of attacker-influenced sizes is fallible and bounded by explicit limits.
- The decoder that verifies candidates is a separate module from the serializer. Tests and
  fuzzing also cross-check output against the C reference decoder, and a CLI test decodes
  krapfli output with every external decoder it finds (reference binary, Homebrew `brotli`,
  Node).
- Three functions on the decode path (`update_cache`, `resolve_short_code`, `peek_bits`) are
  proven against their compiled Rust with Anneal and Lean. See `VERIFICATION.md`.
- `SECURITY_ANALYSIS.md` reviews recent Brotli vulnerabilities and how each class is ruled
  out here. `SECURITY.md` describes how to report a problem.

## Development

```sh
scripts/check.sh                 # full quality gate
ONLY="fmt clippy" scripts/check.sh
KRAPFLI_REF_FILTER=alice cargo test --release --workspace   # quick test run
cargo test --release --workspace                            # full reference matrix
scripts/fetch_upstream.sh        # fetch and build the reference CLI for benchmarks
```

Requirements, quality thresholds, and their current status are in `PROJECT_REQUIREMENTS.md`
and `docs/QUALITY_BASELINE.md`.

## Limitations

- The 3% median target is not met. See Results.
- Function coverage and critical-module line coverage are below the 100% targets because of
  defensive branches that cannot be reached.
- Effort 1 on inputs larger than 4 MiB guarantees "never larger than stock `brotli -q 11`"
  only, not "never larger than the window 22 library default".
- There is no signal handler. An interrupt ends the process; output is written atomically, so
  no partial file is left.
- The CI workflow in `.github/workflows/ci.yml` has not yet been run on a hosted runner.

## License

MIT, as declared in `Cargo.toml`. A top-level `LICENSE` file has not been added yet because
it needs a copyright holder name. Third-party code and data are listed in
`THIRD_PARTY_NOTICES.md`.

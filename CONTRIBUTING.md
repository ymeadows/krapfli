# Contributing to krapfli

Thank you for considering a contribution. krapfli is a Brotli encoder whose output must always
decode to the exact input, so the project is strict about tests and static checks. This page
explains how to get a change merged.

By taking part you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md). Contributions are
accepted under the project's [MIT license](LICENSE).

## Reporting bugs and asking for features

- **Security problems:** do not open a public issue. Follow [SECURITY.md](SECURITY.md).
- **Wrong output:** an output that does not decode to the input, or that a standard Brotli
  decoder rejects, is the most serious kind of bug. Please attach the input file (or the
  smallest input that still shows it), the exact command line, and `krapfli --version`.
- **Output larger than stock `brotli -q 11`:** also a bug. Attach the input and the command.
- **Everything else:** open an issue using the templates. For a larger change, open an issue
  first so the approach can be agreed on before you write code.

## Setting up

You need:

- The Rust toolchain named in `rust-toolchain.toml` (rustup installs it automatically).
- A C compiler. The unmodified Google Brotli encoder is vendored (`krapfli-cref`) and built for
  the tests, fuzzing, and benchmarks, where it is the oracle that `krapfli-seed` (the safe Rust
  seed encoder in the release binary) must match byte for byte.
- For the full gate: `cargo-deny`, `cargo-audit`, `typos`, `cargo-machete`, and Python 3.
- For the npm packages under `integrations/`: Node.js 20 or later.

```sh
git clone https://github.com/ymeadows/krapfli
cd krapfli
scripts/fetch_upstream.sh          # builds the reference brotli binary that tests compare against
cargo build --release -p krapfli-cli
KRAPFLI_REF_FILTER=alice cargo test --release --workspace   # quick test run
```

## Before you open a pull request

Run the quality gate. It is the same script that CI runs:

```sh
scripts/check.sh                   # everything
ONLY="fmt clippy" scripts/check.sh # a subset while iterating
```

The gate covers formatting, Clippy, documentation, tests, dependency policy, advisories,
spelling, unused dependencies, a 600-line limit on source files, and a check that every lint
exception carries a reason.

If you changed anything under `integrations/`:

```sh
cd integrations && npm ci && KRAPFLI_BIN="$PWD/../target/release/krapfli" npm test --workspaces
```

## Rules for code

These are enforced by lints, so the compiler will tell you when one is broken.

- **No `unsafe`.** Every crate has `#![forbid(unsafe_code)]`, except `krapfli-cref` (the wrapper
  around the vendored C encoder) and `krapfli-ffi` (the C interface). This also rules out hand-written SIMD intrinsics.
  `krapfli-seed` is adopted code, and it follows every rule below like the other crates; its
  few local exceptions (measured inline hints, one long argument list, exact float comparisons,
  constant tables, the cast helpers) each carry a reason and are listed in its `PROVENANCE.md`.
- **No panics on any input.** No indexing or slicing with `[]`, no unchecked arithmetic, no `as`
  conversions, and no `unwrap`, `expect`, or `panic!` outside tests. Use `get`, checked or
  saturating arithmetic, `try_from`, and `Result`.
- **Bounded resources.** Any allocation whose size depends on input must be fallible and
  limited.
- **Small units.** Functions stay under 80 lines and a cognitive complexity of 15. Files stay
  under 600 lines.
- **Lint exceptions need a good reason.** Write `#[expect(lint, reason = "...")]`, and keep an
  exception only when both of these hold:
  1. It buys something concrete, such as measured speed or compatibility (for example, output
     that matches the reference encoder byte for byte). State the benefit, and the measurement
     if there is one, in the reason.
  2. The problem the lint exists to prevent either cannot happen at that site or is outweighed
     by the benefit.

  If either is missing, fix the code instead. Code that is only kept alive by a `dead_code`
  exception should be deleted.
- **No new dependencies without discussion.** Each one is attack surface and has to pass
  `cargo deny`.

## Rules for behavior

- **Correctness first.** Every candidate stream is decoded and compared with the input before it
  can be chosen. Do not add a path that skips this.
- **Never larger than the baseline.** The output must not exceed stock `brotli -q 11`.
- **Determinism.** Output depends only on the input, the options, and `--seed`. It must not
  depend on thread count, timing (except under `--time-limit`), or platform.
- **Compression changes need numbers.** Run the benchmark harness in `bench/` on both splits
  and include the before and after figures (sizes and CPU time) in the pull request. Record
  experiments in `docs/development/EXPERIMENTS.md`, including ones that did not work.
- **Speed changes must not change output**, unless the pull request says so and shows the size
  effect.
- **Output changes bump the fingerprint.** Any change that can alter the compressed bytes for
  some input and options (seed plans, optimizer tiers, tie-breaking, defaults that reach the
  encoder, or a new vendored reference encoder) must increment `OUTPUT_EPOCH` in
  `crates/krapfli-cli/src/version.rs` in the same pull request. `krapfli --version --json`
  reports it inside `encoder_fingerprint`, and integrations use that string as a cache key, so a
  missed bump serves stale compressed files. A release that changes the crate version changes
  the fingerprint too; the epoch covers changes between releases.
- **The command line is an interface.** Options, exit codes, environment variables, and the
  `--json` fields are stable (see `docs/CLI.md`, "Stability"). Add options to the table in
  `crates/krapfli-cli/src/args/spec.rs`; `--help`, the completions, `docs/krapfli.1`, and the
  options section of `docs/CLI.md` are generated from it. Regenerate the docs with
  `KRAPFLI_BLESS=1 cargo test -p krapfli-cli docgen`. Human-readable text on standard error is
  not an interface and may change.

## Tests

- Add a test with every behavior change and every bug fix. A bug fix needs a test that fails
  without the fix.
- Property tests use `proptest`. Fuzz targets live in `fuzz/`.
- Mutation testing, coverage, Miri, long fuzz runs, and proof checking are slow, so they live
  in a separate workflow (`.github/workflows/extended.yml`) that maintainers start by hand.
  You can run them locally; see `docs/QUALITY_BASELINE.md` for the commands and the current
  scores.

## Commits and pull requests

- Keep each pull request to one logical change. Small pull requests get reviewed sooner.
- Write commit subjects in the imperative mood ("Fix the window bound check"), and explain why
  in the body when it is not obvious.
- Fill in the pull request template. Say what you tested and what you did not.
- CI must pass. A maintainer reviews every change before it merges.
- Add a line to `CHANGELOG.md` under "Unreleased" for anything a user would notice.

## Releases (maintainers)

1. Start `extended.yml` on the release commit and review the results.
2. Update `CHANGELOG.md` and the version in `Cargo.toml`.
3. Tag `vX.Y.Z` and push the tag. `release.yml` builds the binaries and opens a draft release.
4. Review the draft, then publish it.

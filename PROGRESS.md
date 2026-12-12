# krapfli progress checkpoint

Living checkpoint so work can resume after a usage pause. Update it whenever state changes.

## Standing instructions from the user (December 11, 2026)

- User is away: make best-guess decisions, do not wait for answers.
- No extra usage. If the 5-hour limit is hit, pause everything (including sub-agents) until
  the next reset, then resume.
- Hard stop at 9:00 pm Sunday, December 13, 2026.
- If krapfli beats Brotli quality 11: also profile and improve performance, and look for
  SIMD or other CPU and architecture specific optimizations.
- If the planned techniques do not beat Brotli: be creative, invent new ideas, borrow from
  zstd and others.
- Use cheaper sub-agents (opus, sonnet, haiku) where sensible, and adversarial reviews.

## Done and committed

- PROJECT_REQUIREMENTS.md (with all user changes), EXPERIMENTS.md (D-001 architecture).
- Research: PRIOR_ART.md, SECURITY_ANALYSIS.md, SECURITY.md, MATH_SURVEY.md,
  ENCODER_ANALYSIS.md, VERIFICATION.md (+ verification/ spike, Anneal runs only in a Linux
  container).
- crates/krapfli (core: IR, parser, interpreter, serializer, exact cost).
- crates/krapfli-lz (exact Pareto-frontier match finder).
- crates/krapfli-cref (only FFI/unsafe crate: vendored C encoder for the baseline).
- crates/krapfli-cli (binary `krapfli`; pipeline seeds -> optimize_stream -> verify).
- bench/ + corpus/ (uv harness, 178 files, baselines). Numbers to beat (aggregate bytes):
  dev ref-q11 44,765,713; ref-q11-w24 44,372,067; ref-best 44,194,536.
  heldout ref-q11 35,722,764; ref-q11-w24 35,196,002; ref-best 35,044,201.

## Results so far (see EXPERIMENTS.md E-001, docs/AUDIT_E001.md)

- Dev split, files up to 4 MB: krapfli effort 1 is 1.41% smaller than ref q11, effort 10
  2.17% smaller. Held-out (excluding synthetic): 1.11% and 1.80%. Zero files worse.
- Independent audit confirmed sizes and 5 decoders; decode speed 1.006x baseline.
- Project is viable. 3% target not reached yet.

## Committed since the first checkpoint

- crates/krapfli-opt (parse, dict, entropy, pipeline), crates/krapfli-cli, fuzz/, core
  bug fixes from the adversarial review, bench encoders (snapshot binary
  third_party/build/krapfli-snap1 = commit 9384c3c).

## In flight (agents running as of Friday evening, December 11)

- CLI/bench baseline fix: seed 0 must equal stock `brotli -q 11` (CLI auto window); add
  `ref-q11-cli` encoder. Owns crates/krapfli-cli and bench/.
- Meta-block merge/split optimizer + effort monotonicity fix. Owns
  crates/krapfli-opt/src/meta and pipeline.rs.
- Entropy-stage profiling and speed-up with thread limit. Owns src/entropy.
- Header-aware prefix codes and serializer fallbacks-to-errors. Owns crates/krapfli
  prefix/ and encode/.
- crates/krapfli-verified + Anneal proofs. Owns that crate and verification/.
- CI, deny.toml, scripts/check.sh, coverage and mutation baseline (docs/).

## Next

1. As agents report: review, run workspace fmt/clippy/tests, commit each separately.
2. Rebuild snapshot (snap2), rerun dev + held-out including files over 4 MB, against
   ref-q11, ref-q11-cli and ref-best; log E-002.
3. Apply clippy disallowed-methods across the workspace (126 sites; see
   docs/proposed-clippy-disallowed.toml when it exists).
4. Raise coverage and mutation scores to the thresholds; integrate krapfli-verified into
   the core crate.
5. Recalibrate effort presets (effort 1 is about 5.5x q11 CPU, effort 10 about 95x).
6. Parser performance and SIMD-friendly loops (krapfli-lz, parse), profiling.
7. More compression ideas if under 3%: parser aware of block-switch costs, joint
   parse/split iteration at higher effort, multiple seeds crossover, exact solvers on small
   subproblems (see MATH_SURVEY.md shortlist).
8. README, final benchmark report with Pareto data, browser decode test.

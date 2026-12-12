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

## Committed Saturday, December 12 (early morning)

- `f3f2c11` quality gate (`scripts/check.sh`), CI workflow, `deny.toml`, `docs/QUALITY_BASELINE.md`.
- `dfb508b` entropy stage 3.7x to 5x cheaper, effort tiers are supersets, thread limit honored.
- `94621eb` meta-block merge, split, window lowering; effort guard in `pipeline.rs`.
- `e96d202` header-aware prefix codes (`SerializeOptions::strongest()`), used once on the final stream.
- `a0ecd08` E-002: snapshot 2 (`third_party/build/krapfli-snap2/krapfli`) against stock `brotli -q 11`.
  Held-out median 1.2% (effort 1) and 1.8% (effort 10); dev 1.4% and 2.05%. Zero failures, zero worse.

## In flight (agents running as of Saturday, December 12, about 1 am)

- Parser gains and peak memory (owns `crates/krapfli-opt/src/parse`, may edit `pipeline.rs`, `krapfli-lz`).
- Optimizer crate test coverage (tests only, `crates/krapfli-opt`), includes a hang-guard test.
- Critical-module mutation tests (tests only, `crates/krapfli` bit I/O, context, distance, validate; `krapfli-lz`).
- `crates/krapfli-verified` plus Anneal proofs (owns that crate, `verification/`, VERIFICATION.md).
  Uncommitted; its cross-check test did not compile at last check.

## Next

1. Integrate each agent hand-back: fmt, clippy `-D warnings`, tests, separate commit.
2. After the parser work lands: snapshot 3, rerun E-002 runs as E-003, adversarial audit of the claims.
3. Peak memory (2.7 GB at effort 1 on the largest dev file) and time/memory budgets in the optimizer API.
4. Recalibrate effort presets (effort 1 is about 5x q11 CPU, effort 10 about 60x to 80x).
5. Apply `docs/proposed-clippy-disallowed.toml` (145 non-test sites); get `scripts/check.sh` green.
6. Coverage and mutation thresholds (see `docs/QUALITY_BASELINE.md`); rerun mutation shards.
7. Integrate `krapfli-verified` into the core crate.
8. README, final benchmark report with Pareto frontier, cross-decoder tests, browser decode test.
9. Hard stop 9 pm Sunday, December 13, 2026. No extra usage. Pause on the 5-hour limit.

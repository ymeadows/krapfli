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

## Committed Saturday, December 12 (through early afternoon)

- `53a18cb`, `fdd335f` mutation-killing and coverage tests; `0e84c4f` verified crate; `d62942b` verified
  functions on the decode path and checked helpers in all crates except the optimizer.
- `ee5b80f`, `c849c81` parser memory (sliding window, segmented DP) and speed; restarts.
- `1074b31` bounded prefix code search; `36e4b7c` chained effort tiers (1, 5, 10), seed derivation and
  dedupe, time and memory budgets.
- `2aa9c3c` E-003 (snapshot 3, `third_party/build/krapfli-snap3/krapfli`): held-out medians 1.42% (e1, 3.7x CPU),
  1.73% (e5, 10.5x), 1.87% (e10, 17.6x). Zero failures, never larger than stock `brotli -q 11`.
- `d194629` E-004 headroom analysis: modeling converged for a fixed parse, parse search saturates,
  estimated ceiling 2.2% to 2.4% median. Kick restart and boundary cuts added (e10 CPU now about 36x).

## In flight (agents running as of Saturday, December 12, early afternoon)

- Skeptic review of the E-004 ceiling claim (may add files under `crates/krapfli-opt/examples/` only).
- Optimizer crate lint migration, applying `docs/clippy-disallowed.patch` to `clippy.toml`, and getting
  `scripts/check.sh` green. Output bytes must not change.

## Next

1. Integrate hand-backs: fmt, clippy `-D warnings`, tests, separate commits.
2. Act on the skeptic's findings if any refute the ceiling; otherwise accept about 2% and record it.
3. Done in E-006: the kick moved to effort 11 and up; effort 10 gained literal clustering and a
   quality 10 basin seed; K-piece splits and basin restarts start at effort 11. Next: snapshot 4
   on dev and held-out.
4. Coverage and mutation thresholds per `docs/QUALITY_BASELINE.md`; rerun mutation shards; fuzz `ir_build`
   needs a pruned corpus.
5. README, final benchmark report with Pareto frontier, cross-decoder tests in the suite, browser decode test.
6. Fresh adversarial audit of final claims (like `docs/AUDIT_E001.md`).
7. Hard stop 9 pm Sunday, December 13, 2026. No extra usage. Pause on the 5-hour limit.

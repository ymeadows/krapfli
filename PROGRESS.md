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

## Committed Saturday, December 12 (afternoon)

- `d6bb63c` clippy disallowed lists on workspace-wide; `6829cc5` coverage and cross-decoder tests.
- `f591b94` README.
- `e481bef` E-006 tail fixes: quality 10 basin seed and from-scratch literal clustering at effort 10;
  kick restart, basin restarts, and K-piece splits at effort 11 and up.
- `bce969b` `--threads` is now honored inside the entropy stage (it used up to 8 threads before).
- `48a7d25` lower-group finalists stop at their own tier (effort 10 CPU 55x to 46x on dev).
- E-006 full-corpus numbers (snapshots 4 and 5): held-out medians 1.42% (e1, 4.3x), 1.82% (e5, 12.3x),
  1.98% (e10, 42x). Zero failures, never larger than stock, monotone in effort.

## Committed Saturday, December 12 (evening)

- `432b8f4` final audit (`docs/AUDIT_FINAL.md`) acted on: the output can no longer replace a file that
  standard input is redirected from; README and E-006 corrected (held-out split not fully clean, effort 1
  versus the window 22 default, leftover temporary file after a kill, no memory cap without
  `--memory-limit`).
- `a044eb3` profile-driven speed-ups with byte-identical output (about 3.5%, 5%, and 15% less CPU at
  efforts 1, 5, and 10 on a small file set); `aea09e6` full link-time optimization.

## In flight (as of 8:20 pm, December 12, 2026)

- Mutation run (`scratchpad/mut/run.sh`, outputs in `scratchpad/mut/out-*`). Done: `krapfli-lz`
  (4 missed, 151 caught, 8 timeouts), `krapfli` (299 missed, 1,105 caught, 11 timeouts), `krapfli-cli`
  (56 missed, 379 caught, 6 timeouts). `krapfli-opt` (2,252 mutants) started at 6:41 pm and is running.
- Tests killing 274 of the 299 core survivors are merged (`f178998`); the other 25 are judged equivalent
  in the sub-agent's report. A fresh full mutation pass on the core crate has not been run. The CLI
  survivors (56) have no new tests yet.
- Performance round 2: sub-agent in worktree `scratchpad/perf2`, branch `perf2`. Output must stay
  byte-identical. The owner now permits unsafe SIMD in one isolated crate when a case gains about 5% or
  more; anything added needs an independent adversarial review before merge, then README, SECURITY.md
  and CONTRIBUTING.md wording about unsafe must be updated.
- Web corpus: sub-agent adding a `web` split (1,500 to 2,500 real web assets) to `corpus/manifest.toml`.
  The benchmark on it (efforts 1 and 5, effort 10 on a sample) is still to be run and reported.
- Done this evening: open source files and split workflows (`3a73ea3`), default effort 5, integrations
  and guides (`171f820`), final benchmark summary (`bench/reports/FINAL.md`).
- To do after the sub-agents finish: merge and review, move internal working documents from the
  repository root into `docs/`, rerun `scripts/check.sh`, re-benchmark, record mutation scores in
  `docs/QUALITY_BASELINE.md`, prune and rerun the `ir_build` fuzz corpus.

## Next

1. Done: E-007 logged, README table refreshed. Mutation run in progress
   (`scratchpad/mut/run.sh`, outputs in `scratchpad/mut/out-*`).
2. Mutation runs (optimizer crate, remaining core shards); prune the `ir_build` fuzz corpus and re-fuzz;
   rerun full `scripts/check.sh`.
3. Final benchmark report with Pareto frontier. (Browser decode test done: Chrome 158 decoded four
   outputs served with `Content-Encoding: br`, hashes matched.)
4. Decisions left for the user: the 3% median target is not met (ceiling about 2% to 2.4%); the 100%
   function and critical-module line coverage targets need unreachable defensive branches removed or the
   targets relaxed; a `LICENSE` file needs a copyright holder name; the default effort is 10 although
   effort 5 is the better trade; a signal handler (to remove the temporary file on Ctrl-C) needs a
   dependency or unsafe code.
5. Hard stop 9 pm Sunday, December 13, 2026. No extra usage. Pause on the 5-hour limit.

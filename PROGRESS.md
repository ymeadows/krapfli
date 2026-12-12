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

## In flight (uncommitted, crates/krapfli-opt and fuzz/)

- src/dict/: static dictionary matcher, finished, not committed yet (crate in flux).
- src/entropy/: entropy-stage optimizer agent running.
- src/parse/: optimal parser agent running.
- fuzz/ + fixes in crates/krapfli: adversarial review agent running.

## Next

1. When entropy + parse report: make krapfli-opt lint-clean, unify parse::DictMatch with
   dict::DictMatch, write pipeline.rs (alternate reparse and optimize_entropy per
   meta-block until no exact gain; budgets), commit.
2. Add a krapfli encoder entry to bench/encoders.toml; run dev split vs ref-q11 and
   ref-best; log in EXPERIMENTS.md; then held-out.
3. Adversarial review of the optimizers and of any claimed gain.
4. Add clippy disallowed-methods (see SECURITY_ANALYSIS.md), coverage, mutation, fuzz, CI.
5. Verified crate for scalar helpers (Anneal, narrow scope per requirements 8.1).
6. README, benchmark report, Pareto data.
7. If viable: profiling, SIMD, performance. If not: new ideas (see EXPERIMENTS.md).

## enwik8 (large, optional)

enwik8 (100,000,000 bytes, dev split, marked large) is excluded from the split aggregates
above and from the parameter search: even the quick grid would need roughly 70 runs of about
150 seconds each (the stock q11 run took 151 CPU seconds), and it is not representative of web assets. Stock encoders were measured
on it (`results/baseline-dev-large.json`, `reports/baseline-dev-large.md`):

| encoder | compressed bytes | vs `ref-q11` |
|---|---:|---:|
| `ref-q11` | 27,045,057 | baseline |
| `ref-q11-w24` | 25,742,001 | +4.818% |
| `rust-brotli-q11` | 27,055,870 | -0.040% |
| `rust-brotli-q11-w24` | 25,761,315 | +4.747% |

## What was not run

- `ref-best` on enwik8 (see above). No other file was skipped: the next largest file is
  51 MB (`silesia/mozilla`) and it was searched (the dev search took 32 minutes in total).
- `ref-best-full` only on files up to 2 MB (150 files, both splits;
  `results/search-full-vs-quick-le2MB.json`).
- No earlier krapfli encoder versions exist yet. The `cmd:` encoder and `bench/encoders.toml`
  are where they plug in.

## Reproducing

```sh
scripts/fetch_upstream.sh --with-rust-brotli
cd bench && uv sync && uv run krapfli-bench corpus fetch --include-large
uv run krapfli-bench run --encoders ref-q11 ref-q11-w24 rust-brotli-q11 rust-brotli-q11-w24 \
    rust-brotli-q9.5 rust-brotli-q9.5x --split dev --jobs 4 --out results/baseline-dev-ref.json
uv run krapfli-bench run --encoders ref-q11 ref-best --split dev --jobs 9 \
    --out results/baseline-dev-search.json
# same with --split heldout, then:
scripts/make_baseline_report.sh
```

Cached results make re-runs cheap; use `--no-cache` for fresh timings.

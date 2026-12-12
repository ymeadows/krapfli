# Baseline: unmodified Brotli v1.2.1 and a parameter search over it

This is the Phase 3/4 baseline for krapfli: what the unmodified Google Brotli encoder
(v1.2.1, commit `db24a98a`) achieves on the benchmark corpus with default settings (`ref-q11` is the library default window, lgwin 22; `ref-q11-cli` is the stock command line, which derives the window from the file size), with a
24-bit window, and with the best settings a search over its legal parameters can find. Any
claim that a new encoder is better must beat the `ref-best` column, not just `ref-q11`,
because part of what looks like an improvement over stock is available by parameter
tuning alone.

Everything below was measured by `krapfli-bench` on this machine (Apple M5, 10 cores, macOS
arm64) and every compressed file was decoded with the unmodified reference decoder and
compared byte for byte with the original (0 round-trip failures in all runs). The raw
results are `bench/results/baseline-{dev,heldout}-{ref,search}.json` (CSV beside each).

## Headline

Aggregate compressed bytes over the files of each split (enwik8 excluded; see the end for
it). Gain is relative to `ref-q11`; positive means smaller.

| split | files | original bytes | `ref-q11` (library default, lgwin 22) | `ref-q11-w24` | `ref-best` (quick grid) |
|---|---:|---:|---:|---:|---:|
| dev | 105 | 196,405,598 | 44,765,713 | 44,372,067 (+0.879%) | 44,194,536 (+1.276%) |
| heldout | 72 | 178,553,132 | 35,722,764 | 35,196,002 (+1.475%) | 35,044,201 (+1.900%) |

Per-file view of the same runs (median gain over stock, files improved, worst case):

| split | encoder | mean gain | median gain | files improved | worst file |
|---|---|---:|---:|---:|---:|
| dev | `ref-q11-w24` | +0.095% | +0.000% | 8 of 105 | -0.342% |
| dev | `ref-best` | +0.559% | +0.167% | 96 of 105 | +0.000% |
| heldout | `ref-q11-w24` | +0.129% | +0.000% | 9 of 72 | +0.000% |
| heldout | `ref-best` | +1.090% | +0.136% | 64 of 72 | +0.000% |

`ref-best` never lost to stock on any file (it always includes the stock configuration), so
its worst case is 0. `ref-q11-w24` is a net aggregate win but is worse than stock on two
dev files (for example `pyodide.asm.wasm`, -0.342%).

Most of the aggregate gain comes from the large files: windows larger than 22 bits help
files over 4 MB, and the search picks smaller-than-needed windows and smaller block sizes on
many files. For typical web-sized files the headroom is small: the median gain of `ref-best`
is +0.17% (dev) and +0.14% (heldout), with a long tail (best single files: 7.1%, 6.2%,
5.9% on dev). See `bench/PARAMS.md` for which parameters matter and why.

## Important caveats

- Timing was measured on a shared machine (load average 20 to 40 during the search runs,
  other jobs running) with 4 to 9 measurements in flight. Treat wall times as indicative;
  CPU time and peak RSS are more reliable. Baseline-only runs (`*-ref.json`) used 4 jobs.
  The `ref-best` compress columns describe the winning configuration's single run (taken
  under that contention), the "search CPU" column is the total over all candidates.
- Decompression MB/s includes process start-up and file I/O and is noisy for small files; do
  not read differences between encoders into it.
- The reference decoder is the only decoder used. `rust-brotli-*` rows are the
  dropbox/rust-brotli 9.1.5 CLI, run as a black box (its q9.5 and q9.5x are fast
  experimental modes and are expected to compress worse).
- The parameter search and its grids were designed from a study of 17 dev-split files; the
  held-out split was measured last and not used to tune anything.
- The quick grid evaluates about 70 configurations per file. On the 150 files up to 2 MB
  the full grid found 0.04 percentage points more than the quick grid (see `bench/PARAMS.md`).

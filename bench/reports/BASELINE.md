# Baseline: unmodified Brotli v1.2.1 and a parameter search over it

This is the Phase 3/4 baseline for krapfli: what the unmodified Google Brotli encoder
(v1.2.1, commit `db24a98a`) achieves on the benchmark corpus with stock settings, with a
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

## Split: dev

### Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `ref-q11-w24` | `5a3b9f8af18c7a0a` | Unmodified Google Brotli v1.2.1 CLI, quality 11, lgwin 24 |
| `rust-brotli-q11` | `bcc008b336b87f84` | dropbox/rust-brotli 9.1.5 CLI, quality 11, lgwin 22 |
| `rust-brotli-q11-w24` | `f4677f150501268a` | dropbox/rust-brotli 9.1.5 CLI, quality 11, lgwin 24 |
| `rust-brotli-q9.5` | `2e0f35c43aed62cc` | dropbox/rust-brotli 9.1.5 CLI, experimental quality 9.5 (fast, large) |
| `rust-brotli-q9.5x` | `9237ff558fb3148f` | dropbox/rust-brotli 9.1.5 CLI, experimental quality 9.5x |
| `ref-best` | `9b6c106b754e0ee2` | Best-of-many parameter search (quick grid) over the unmodified Google Brotli v1.2.1 encoder via refenc, round-trip verified |

### Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 105 | 0 | 196,405,598 | 44,765,713 | 44,765,713 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/bib) | 0.0% (0/105; 105 equal, 0 worse) |
| `ref-q11-w24` | 105 | 0 | 196,405,598 | 44,765,713 | 44,372,067 | +0.879% | +0.095% | +0.000% | -0.342% (web/wasm/pyodide-0.25.0.asm.wasm) | 7.6% (8/105; 95 equal, 2 worse) |
| `rust-brotli-q11` | 105 | 0 | 196,405,598 | 44,765,713 | 44,827,907 | -0.139% | -0.052% | -0.001% | -1.670% (web/image/pillow-hopper.tif) | 24.8% (26/105; 26 equal, 53 worse) |
| `rust-brotli-q11-w24` | 105 | 0 | 196,405,598 | 44,765,713 | 44,420,511 | +0.771% | +0.049% | +0.000% | -1.670% (web/image/pillow-hopper.tif) | 30.5% (32/105; 26 equal, 47 worse) |
| `rust-brotli-q9.5` | 105 | 0 | 196,405,598 | 44,765,713 | 47,672,311 | -6.493% | -7.840% | -7.962% | -34.501% (web/json/vega-stocks.csv) | 1.9% (2/105; 8 equal, 95 worse) |
| `rust-brotli-q9.5x` | 105 | 0 | 196,405,598 | 44,765,713 | 50,324,373 | -12.417% | -8.275% | -7.970% | -53.729% (silesia/nci) | 1.9% (2/105; 8 equal, 95 worse) |
| `ref-best` | 105 | 0 | 196,405,598 | 44,765,713 | 44,194,536 | +1.276% | +0.559% | +0.167% | +0.000% (synthetic/empty) | 91.4% (96/105; 9 equal, 0 worse) |

### Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 218.8 | 214.8 | - | - | 0.90 | 117.0 | 348.5 | 9.8 |
| `ref-q11-w24` | 231.7 | 227.6 | - | - | 0.85 | 255.6 | 344.3 | 22.9 |
| `rust-brotli-q11` | 174.0 | 170.8 | - | - | 1.13 | 127.7 | 322.3 | 9.4 |
| `rust-brotli-q11-w24` | 187.9 | 184.4 | - | - | 1.05 | 256.8 | 324.7 | 22.9 |
| `rust-brotli-q9.5` | 41.372 | 40.412 | - | - | 4.75 | 156.2 | 352.0 | 9.4 |
| `rust-brotli-q9.5x` | 42.007 | 41.288 | - | - | 4.68 | 180.6 | 328.7 | 9.9 |
| `ref-best` | 290.7 | 277.3 | 15576.7 | 7315 | 0.68 | 636.8 | 245.1 | 23.7 |

### Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11-w24` | `rust-brotli-q11` | `rust-brotli-q11-w24` | `rust-brotli-q9.5` | `rust-brotli-q9.5x` | `ref-best` |
|---|---|---|---|---|---|---|---|
| binary | 12 | +0.808% (+0.000%) | -0.155% (-0.008%) | +0.661% (+0.011%) | -4.937% (-3.430%) | -10.052% (-3.466%) | +1.254% (+0.414%) |
| css | 7 | +0.000% (+0.000%) | -0.059% (+0.000%) | -0.059% (+0.000%) | -11.973% (-12.661%) | -11.762% (-12.661%) | +0.461% (+0.322%) |
| font | 2 | +0.000% (+0.000%) | -0.056% (-0.058%) | -0.056% (-0.058%) | -1.275% (-1.323%) | -1.210% (-1.255%) | +0.277% (+0.287%) |
| html | 6 | +0.000% (+0.000%) | -0.045% (-0.018%) | -0.045% (-0.018%) | -9.054% (-8.684%) | -8.721% (-8.587%) | +0.124% (+0.160%) |
| incompressible | 3 | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) |
| js | 12 | +0.000% (+0.000%) | -0.028% (+0.000%) | -0.028% (+0.000%) | -7.336% (-5.400%) | -6.988% (-5.158%) | +0.074% (+0.103%) |
| json | 10 | +0.000% (+0.000%) | -0.086% (-0.059%) | -0.086% (-0.059%) | -12.776% (-11.734%) | -11.894% (-11.387%) | +0.321% (+0.267%) |
| repetitive | 3 | +0.000% (+0.000%) | +0.016% (+0.000%) | +0.016% (+0.000%) | -9.908% (+0.000%) | -9.593% (+0.000%) | +0.594% (+0.592%) |
| source | 12 | +1.371% (+0.000%) | -0.082% (-0.036%) | +1.381% (-0.022%) | -7.331% (-7.981%) | -23.085% (-8.028%) | +1.520% (+0.075%) |
| svg | 5 | +0.000% (+0.000%) | -0.042% (+0.000%) | -0.042% (+0.000%) | -8.969% (-6.347%) | -7.775% (-6.292%) | +0.182% (+0.616%) |
| synthetic | 3 | +0.000% (+0.000%) | -0.013% (+0.000%) | -0.013% (+0.000%) | -1.520% (-5.915%) | -1.398% (-5.428%) | +0.006% (+0.001%) |
| text | 20 | +2.033% (+0.000%) | -0.129% (-0.004%) | +1.894% (+0.000%) | -13.439% (-9.924%) | -23.403% (-9.999%) | +2.139% (+0.129%) |
| tiny | 2 | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) |
| wasm | 3 | -0.255% (+0.000%) | -0.251% (-0.004%) | -0.219% (-0.004%) | -6.202% (-6.294%) | -6.522% (-6.456%) | +0.992% (+0.461%) |
| xml | 5 | -0.032% (+0.000%) | +0.006% (+0.013%) | +0.015% (+0.013%) | -9.762% (-9.192%) | -9.149% (-9.212%) | +0.219% (+0.348%) |

| category | `ref-q11` bytes | `ref-q11-w24` bytes | `rust-brotli-q11` bytes | `rust-brotli-q11-w24` bytes | `rust-brotli-q9.5` bytes | `rust-brotli-q9.5x` bytes | `ref-best` bytes |
|---|---|---|---|---|---|---|---|
| binary | 27,534,485 | 27,312,014 | 27,577,084 | 27,352,560 | 28,893,904 | 30,302,115 | 27,189,289 |
| css | 91,922 | 91,922 | 91,976 | 91,976 | 102,928 | 102,734 | 91,498 |
| font | 302,077 | 302,077 | 302,247 | 302,247 | 305,929 | 305,732 | 301,241 |
| html | 386,163 | 386,163 | 386,337 | 386,337 | 421,125 | 419,841 | 385,684 |
| incompressible | 1,104,574 | 1,104,574 | 1,104,574 | 1,104,574 | 1,104,574 | 1,104,574 | 1,104,574 |
| js | 650,529 | 650,529 | 650,708 | 650,708 | 698,250 | 695,986 | 650,048 |
| json | 683,844 | 683,844 | 684,433 | 684,433 | 771,214 | 765,178 | 681,651 |
| repetitive | 38,372 | 38,372 | 38,366 | 38,366 | 42,174 | 42,053 | 38,144 |
| source | 4,141,101 | 4,084,315 | 4,144,494 | 4,083,903 | 4,444,689 | 5,097,080 | 4,078,170 |
| svg | 124,997 | 124,997 | 125,049 | 125,049 | 136,208 | 134,715 | 124,769 |
| synthetic | 263,080 | 263,080 | 263,114 | 263,114 | 267,079 | 266,759 | 263,064 |
| text | 5,997,083 | 5,875,144 | 6,004,811 | 5,883,520 | 6,803,058 | 7,400,598 | 5,868,795 |
| tiny | 36 | 36 | 36 | 36 | 36 | 36 | 36 |
| wasm | 2,889,230 | 2,896,604 | 2,896,491 | 2,895,550 | 3,068,430 | 3,077,678 | 2,860,576 |
| xml | 558,220 | 558,396 | 558,187 | 558,138 | 612,713 | 609,294 | 556,997 |


## Split: heldout

### Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `ref-q11-w24` | `5a3b9f8af18c7a0a` | Unmodified Google Brotli v1.2.1 CLI, quality 11, lgwin 24 |
| `rust-brotli-q11` | `bcc008b336b87f84` | dropbox/rust-brotli 9.1.5 CLI, quality 11, lgwin 22 |
| `rust-brotli-q11-w24` | `f4677f150501268a` | dropbox/rust-brotli 9.1.5 CLI, quality 11, lgwin 24 |
| `rust-brotli-q9.5` | `2e0f35c43aed62cc` | dropbox/rust-brotli 9.1.5 CLI, experimental quality 9.5 (fast, large) |
| `rust-brotli-q9.5x` | `9237ff558fb3148f` | dropbox/rust-brotli 9.1.5 CLI, experimental quality 9.5x |
| `ref-best` | `9b6c106b754e0ee2` | Best-of-many parameter search (quick grid) over the unmodified Google Brotli v1.2.1 encoder via refenc, round-trip verified |

### Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 72 | 0 | 178,553,132 | 35,722,764 | 35,722,764 | +0.000% | +0.000% | +0.000% | +0.000% (calgary/book1) | 0.0% (0/72; 72 equal, 0 worse) |
| `ref-q11-w24` | 72 | 0 | 178,553,132 | 35,722,764 | 35,196,002 | +1.475% | +0.129% | +0.000% | +0.000% (calgary/book1) | 12.5% (9/72; 63 equal, 0 worse) |
| `rust-brotli-q11` | 72 | 0 | 178,553,132 | 35,722,764 | 36,019,546 | -0.831% | -0.988% | -0.023% | -69.198% (synthetic/counter-u32-1m) | 20.8% (15/72; 17 equal, 40 worse) |
| `rust-brotli-q11-w24` | 72 | 0 | 178,553,132 | 35,722,764 | 35,495,460 | +0.636% | -0.859% | +0.000% | -69.198% (synthetic/counter-u32-1m) | 30.6% (22/72; 17 equal, 33 worse) |
| `rust-brotli-q9.5` | 72 | 0 | 178,553,132 | 35,722,764 | 38,952,440 | -9.041% | -8.445% | -8.000% | -65.893% (web/css/tailwind-2.2.19.min.css) | 1.4% (1/72; 5 equal, 66 worse) |
| `rust-brotli-q9.5x` | 72 | 0 | 178,553,132 | 35,722,764 | 42,592,182 | -19.230% | -9.059% | -7.649% | -64.192% (web/css/tailwind-2.2.19.min.css) | 1.4% (1/72; 5 equal, 66 worse) |
| `ref-best` | 72 | 0 | 178,553,132 | 35,722,764 | 35,044,201 | +1.900% | +1.090% | +0.136% | +0.000% (synthetic/one-byte) | 88.9% (64/72; 8 equal, 0 worse) |

### Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 186.7 | 185.2 | - | - | 0.96 | 112.3 | 393.6 | 7.8 |
| `ref-q11-w24` | 197.2 | 195.5 | - | - | 0.91 | 241.7 | 389.5 | 19.7 |
| `rust-brotli-q11` | 146.1 | 145.0 | - | - | 1.22 | 132.5 | 391.0 | 7.8 |
| `rust-brotli-q11-w24` | 161.4 | 159.8 | - | - | 1.11 | 253.2 | 390.8 | 19.5 |
| `rust-brotli-q9.5` | 31.661 | 31.078 | - | - | 5.64 | 153.8 | 388.1 | 7.8 |
| `rust-brotli-q9.5x` | 33.083 | 32.459 | - | - | 5.40 | 189.1 | 355.8 | 7.8 |
| `ref-best` | 364.6 | 262.2 | 15525.9 | 5238 | 0.49 | 399.5 | 275.3 | 20.3 |

### Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11-w24` | `rust-brotli-q11` | `rust-brotli-q11-w24` | `rust-brotli-q9.5` | `rust-brotli-q9.5x` | `ref-best` |
|---|---|---|---|---|---|---|---|
| binary | 6 | +0.064% (+0.000%) | -0.094% (-0.092%) | -0.025% (-0.042%) | -4.417% (-5.537%) | -4.576% (-5.556%) | +0.233% (+0.349%) |
| css | 8 | +0.000% (+0.000%) | +0.374% (-0.021%) | +0.374% (-0.021%) | -45.315% (-8.804%) | -44.604% (-8.642%) | +1.345% (+0.277%) |
| font | 4 | +0.000% (+0.000%) | +0.010% (+0.025%) | +0.010% (+0.025%) | -1.783% (-1.744%) | -1.891% (-1.827%) | +0.140% (+0.130%) |
| html | 5 | +0.346% (+0.000%) | -0.069% (-0.085%) | +0.266% (-0.085%) | -10.654% (-9.532%) | -9.791% (-9.178%) | +0.364% (+0.027%) |
| incompressible | 2 | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) |
| js | 13 | +0.366% (+0.000%) | -0.068% (-0.035%) | +0.311% (-0.023%) | -9.477% (-6.107%) | -10.216% (-6.116%) | +0.397% (+0.061%) |
| json | 3 | +0.000% (+0.000%) | -0.018% (+0.000%) | -0.018% (+0.000%) | -12.019% (-8.012%) | -11.737% (-7.595%) | +0.202% (+0.282%) |
| repetitive | 1 | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | +12.162% (+12.162%) |
| source | 9 | +0.000% (+0.000%) | -0.047% (+0.000%) | -0.047% (+0.000%) | -10.414% (-8.193%) | -9.388% (-8.176%) | +0.045% (+0.069%) |
| svg | 4 | +0.000% (+0.000%) | -0.075% (+0.000%) | -0.075% (+0.000%) | -7.715% (-6.571%) | -7.676% (-6.571%) | +0.249% (+1.437%) |
| synthetic | 4 | +0.000% (+0.000%) | -39.808% (-0.008%) | -39.808% (-0.008%) | +16.230% (-4.147%) | +16.287% (-4.147%) | +18.026% (+0.129%) |
| text | 4 | +3.228% (+0.137%) | -0.036% (-0.042%) | +3.155% (+0.080%) | -11.373% (-11.058%) | -34.117% (-11.533%) | +3.239% (+0.158%) |
| tiny | 2 | +0.000% (+0.000%) | +0.000% (+0.000%) | +0.000% (+0.000%) | -13.821% (-7.203%) | -13.821% (-7.203%) | +5.691% (+2.966%) |
| wasm | 4 | +1.177% (+0.925%) | -0.233% (-0.221%) | +0.951% (+0.658%) | -9.906% (-9.787%) | -18.530% (-13.316%) | +1.333% (+1.283%) |
| xml | 3 | +0.000% (+0.000%) | -0.056% (-0.052%) | -0.056% (-0.052%) | -9.676% (-9.926%) | -9.523% (-9.861%) | +0.025% (+0.051%) |

| category | `ref-q11` bytes | `ref-q11-w24` bytes | `rust-brotli-q11` bytes | `rust-brotli-q11-w24` bytes | `rust-brotli-q9.5` bytes | `rust-brotli-q9.5x` bytes | `ref-best` bytes |
|---|---|---|---|---|---|---|---|
| binary | 5,474,672 | 5,471,192 | 5,479,817 | 5,476,068 | 5,716,467 | 5,725,200 | 5,461,910 |
| css | 222,267 | 222,267 | 221,435 | 221,435 | 322,987 | 321,407 | 219,278 |
| font | 783,937 | 783,937 | 783,857 | 783,857 | 797,917 | 798,763 | 782,842 |
| html | 1,161,087 | 1,157,075 | 1,161,892 | 1,157,993 | 1,284,790 | 1,274,770 | 1,156,855 |
| incompressible | 214,495 | 214,495 | 214,495 | 214,495 | 214,495 | 214,495 | 214,495 |
| js | 2,800,479 | 2,790,234 | 2,802,371 | 2,791,774 | 3,065,869 | 3,086,574 | 2,789,358 |
| json | 117,297 | 117,297 | 117,318 | 117,318 | 131,395 | 131,064 | 117,060 |
| repetitive | 74 | 74 | 74 | 74 | 74 | 74 | 65 |
| source | 548,118 | 548,118 | 548,375 | 548,375 | 605,201 | 599,574 | 547,873 |
| svg | 36,215 | 36,215 | 36,242 | 36,242 | 39,009 | 38,995 | 36,125 |
| synthetic | 644,667 | 644,667 | 901,293 | 901,293 | 540,039 | 539,670 | 528,458 |
| text | 11,270,175 | 10,906,395 | 11,274,226 | 10,914,568 | 12,551,941 | 15,115,192 | 10,905,157 |
| tiny | 123 | 123 | 123 | 123 | 140 | 140 | 116 |
| wasm | 12,341,019 | 12,195,774 | 12,369,828 | 12,223,645 | 13,563,514 | 14,627,827 | 12,176,497 |
| xml | 108,139 | 108,139 | 108,200 | 108,200 | 118,602 | 118,437 | 108,112 |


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

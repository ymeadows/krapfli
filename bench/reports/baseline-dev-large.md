# Baseline report: enwik8 (large, dev split)

- Result sets: baseline-dev-large
- Split: dev; created: 2026-12-11T22:21:51+00:00
- Machine: macOS-26.7.3-arm64-arm-64bit-Mach-O (Apple M5, 10 cores); jobs: [4]
- Decoder: brotli 1.2.1 (sha256 2f1cf2a053ea...)
- Baseline: `ref-q11`. Improvement is percent smaller than the baseline; positive is better, negative is worse.

## Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `ref-q11-w24` | `5a3b9f8af18c7a0a` | Unmodified Google Brotli v1.2.1 CLI, quality 11, lgwin 24 |
| `rust-brotli-q11` | `bcc008b336b87f84` | dropbox/rust-brotli 9.1.5 CLI, quality 11, lgwin 22 |
| `rust-brotli-q11-w24` | `f4677f150501268a` | dropbox/rust-brotli 9.1.5 CLI, quality 11, lgwin 24 |

## Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 1 | 0 | 100,000,000 | 27,045,057 | 27,045,057 | +0.000% | +0.000% | +0.000% | +0.000% (lctb/enwik8) | 0.0% (0/1; 1 equal, 0 worse) |
| `ref-q11-w24` | 1 | 0 | 100,000,000 | 27,045,057 | 25,742,001 | +4.818% | +4.818% | +4.818% | +4.818% (lctb/enwik8) | 100.0% (1/1; 0 equal, 0 worse) |
| `rust-brotli-q11` | 1 | 0 | 100,000,000 | 27,045,057 | 27,055,870 | -0.040% | -0.040% | -0.040% | -0.040% (lctb/enwik8) | 0.0% (0/1; 0 equal, 1 worse) |
| `rust-brotli-q11-w24` | 1 | 0 | 100,000,000 | 27,045,057 | 25,761,315 | +4.747% | +4.747% | +4.747% | +4.747% (lctb/enwik8) | 100.0% (1/1; 0 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11` | 167.0 | 151.0 | - | - | 0.60 | 112.5 | 484.1 | 7.3 |
| `ref-q11-w24` | 181.4 | 165.5 | - | - | 0.55 | 337.3 | 457.5 | 19.4 |
| `rust-brotli-q11` | 141.5 | 127.0 | - | - | 0.71 | 150.3 | 395.5 | 7.3 |
| `rust-brotli-q11-w24` | 161.7 | 146.1 | - | - | 0.62 | 375.2 | 392.8 | 19.4 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11-w24` | `rust-brotli-q11` | `rust-brotli-q11-w24` |
|---|---|---|---|---|
| xml | 1 | +4.818% (+4.818%) | -0.040% (-0.040%) | +4.747% (+4.747%) |

| category | `ref-q11` bytes | `ref-q11-w24` bytes | `rust-brotli-q11` bytes | `rust-brotli-q11-w24` bytes |
|---|---|---|---|---|
| xml | 27,045,057 | 25,742,001 | 27,055,870 | 25,761,315 |

## Per-file results

Bytes per encoder; for non-baseline encoders the gain over the baseline follows in parentheses.

| file | category | original | `ref-q11` | `ref-q11-w24` | `rust-brotli-q11` | `rust-brotli-q11-w24` |
|---|---|---|---|---|---|---|
| `lctb/enwik8` | xml | 100,000,000 | 27,045,057 | 25,742,001 (+4.818%) | 27,055,870 (-0.040%) | 25,761,315 (+4.747%) |


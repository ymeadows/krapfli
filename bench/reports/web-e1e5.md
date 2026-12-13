# Web split, snapshot 7, efforts 1 and 5

- Result sets: web-e1e5
- Split: web; created: 2026-12-13T12:55:51+00:00
- Machine: macOS-26.7.3-arm64-arm-64bit-Mach-O (Apple M5, 10 cores); jobs: [6]
- Decoder: brotli 1.2.1 (sha256 2f1cf2a053ea...)
- Baseline: `ref-q11-cli`. Improvement is percent smaller than the baseline; positive is better, negative is worse.

## Encoders

| encoder | version | description |
|---|---|---|
| `ref-q11-cli` | `11bcf754b6e6195f` | Unmodified Google Brotli v1.2.1 CLI, quality 11, stock CLI window rule (no --lgwin: size-derived window, at most 24) |
| `ref-q11` | `2c53f0edc53641ce` | Unmodified Google Brotli v1.2.1 CLI, quality 11, library default window (lgwin 22) |
| `krapfli7-e1` | `236f28ab563d8aea` | krapfli snapshot 7 (merge of performance round 2, same output bytes as snapshot 6), effort 1 |
| `krapfli7-e5` | `edcdfef91b772744` | krapfli snapshot 7, effort 5 |

## Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 1986 | 0 | 385,002,517 | 81,797,705 | 81,797,705 | +0.000% | +0.000% | +0.000% | +0.000% (html/git-docs/2.43.0/git-archive.html) | 0.0% (0/1986; 1986 equal, 0 worse) |
| `ref-q11` | 1986 | 0 | 385,002,517 | 81,797,705 | 81,806,752 | -0.011% | +0.034% | +0.000% | -0.210% (npm/simple-icons/16.41.0/index.js) | 25.1% (498/1986; 1419 equal, 69 worse) |
| `krapfli7-e1` | 1982 | 0 | 384,640,619 | 81,709,061 | 79,892,501 | +2.223% | +2.637% | +2.026% | +0.169% (npm/zod/4.6.7/v4/locales/tk.js) | 100.0% (1982/1982; 0 equal, 0 worse) |
| `krapfli7-e5` | 1982 | 0 | 384,640,619 | 81,709,061 | 79,373,045 | +2.859% | +3.118% | +2.471% | +0.169% (npm/zod/4.6.7/v4/locales/tk.js) | 100.0% (1982/1982; 0 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 2946.3 | 571.0 | - | - | 0.13 | 168.6 | 44.0 | 11.3 |
| `ref-q11` | 2917.7 | 569.5 | - | - | 0.13 | 120.7 | 46.1 | 7.4 |
| `krapfli7-e1` | 4016.8 | 1998.4 | - | - | 0.10 | 373.3 | 57.9 | 11.0 |
| `krapfli7-e5` | 11911.9 | 5713.7 | - | - | 0.03 | 439.8 | 60.0 | 11.0 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11` | `krapfli7-e1` | `krapfli7-e5` |
|---|---|---|---|---|
| css | 236 | +0.005% (+0.000%) | +2.757% (+2.093%) | +3.276% (+2.512%) |
| font | 78 | +0.018% (+0.000%) | +2.242% (+1.794%) | +3.062% (+2.541%) |
| html | 197 | +0.002% (+0.000%) | +1.855% (+1.629%) | +2.203% (+1.914%) |
| js | 787 | -0.016% (+0.000%) | +1.716% (+1.654%) | +2.144% (+2.010%) |
| json | 236 | -0.007% (+0.000%) | +1.934% (+2.542%) | +2.683% (+3.279%) |
| source | 59 | +0.002% (+0.000%) | +1.140% (+1.799%) | +1.414% (+2.054%) |
| sourcemap | 98 | -0.004% (+0.000%) | +1.246% (+1.530%) | +1.579% (+1.985%) |
| svg | 157 | +0.012% (+0.000%) | +2.698% (+4.913%) | +3.840% (+5.411%) |
| text | 9 | +0.005% (+0.000%) | +6.950% (+3.746%) | +8.314% (+4.714%) |
| wasm | 90 | -0.019% (+0.000%) | +2.935% (+2.786%) | +3.761% (+3.521%) |
| xml | 39 | +0.009% (+0.000%) | +1.944% (+2.233%) | +2.359% (+2.638%) |

| category | `ref-q11-cli` bytes | `ref-q11` bytes | `krapfli7-e1` bytes | `krapfli7-e5` bytes |
|---|---|---|---|---|
| css | 1,502,560 | 1,502,490 | 1,456,887 | 1,449,114 |
| font | 8,044,522 | 8,043,109 | 7,864,144 | 7,798,214 |
| html | 1,729,722 | 1,729,686 | 1,697,628 | 1,691,609 |
| js | 25,475,898 | 25,480,016 | 25,038,840 | 24,929,746 |
| json | 6,802,729 | 6,803,212 | 6,653,400 | 6,602,535 |
| source | 633,321 | 633,306 | 626,103 | 624,363 |
| sourcemap | 6,737,961 | 6,738,250 | 6,653,977 | 6,631,583 |
| svg | 485,584 | 485,527 | 472,484 | 466,937 |
| text | 44,045 | 44,043 | 40,984 | 40,383 |
| wasm | 30,209,172 | 30,214,934 | 29,258,433 | 29,009,489 |
| xml | 132,191 | 132,179 | 129,621 | 129,072 |


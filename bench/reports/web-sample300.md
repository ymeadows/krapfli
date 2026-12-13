# Web split, 300-file timing sample, snapshot 7, efforts 1, 5, and 10

- Result sets: web-sample300
- Split: web; created: 2026-12-13T13:05:19+00:00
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
| `krapfli7-e10` | `a1cdcb9d9d0cb502` | krapfli snapshot 7, effort 10 |

## Aggregate results

Comparison covers only files where both the encoder and the baseline succeeded and round-tripped. Files that failed or were skipped are counted in the `failed/skipped` column.

| encoder | files | failed/skipped | original bytes | baseline bytes | encoder bytes | aggregate gain | mean gain | median gain | worst case | files improved |
|---|---|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 302 | 0 | 49,204,191 | 11,033,376 | 11,033,376 | +0.000% | +0.000% | +0.000% | +0.000% (html/git-docs/2.43.0/git-archive.html) | 0.0% (0/302; 302 equal, 0 worse) |
| `ref-q11` | 302 | 0 | 49,204,191 | 11,033,376 | 11,033,303 | +0.001% | +0.036% | +0.000% | -0.019% (html/node-docs/20.11.0/tracing.html) | 26.8% (81/302; 213 equal, 8 worse) |
| `krapfli7-e1` | 302 | 0 | 49,204,191 | 11,033,376 | 10,791,983 | +2.188% | +2.609% | +1.978% | +0.785% (npm/@expo-google-fonts/lato/0.4.1/400Regular/Lato_400Regular.ttf) | 100.0% (302/302; 0 equal, 0 worse) |
| `krapfli7-e5` | 302 | 0 | 49,204,191 | 11,033,376 | 10,718,590 | +2.853% | +3.050% | +2.409% | +0.860% (npm/@expo-google-fonts/noto-serif/0.4.2/index.js) | 100.0% (302/302; 0 equal, 0 worse) |
| `krapfli7-e10` | 302 | 0 | 49,204,191 | 11,033,376 | 10,660,616 | +3.378% | +3.396% | +2.679% | +0.860% (npm/@expo-google-fonts/noto-serif/0.4.2/index.js) | 100.0% (302/302; 0 equal, 0 worse) |

## Timing and memory

Times are sums over the files compared above (each file measured once, possibly while other jobs ran concurrently). For `ref-best*` encoders the compress columns describe the winning configuration only; the search column is the total CPU spent over all candidate configurations. Decompression uses the unmodified reference decoder; MB/s is original bytes divided by the best of up to 5 runs of wall time (includes process start-up, so tiny files are dominated by it).

| encoder | compress wall s | compress CPU s | search CPU s | configs run | compress MB/s | compress peak RSS MiB | decompress MB/s | decompress peak RSS MiB |
|---|---|---|---|---|---|---|---|---|
| `ref-q11-cli` | 54.613 | 53.888 | - | - | 0.90 | 60.5 | 54.7 | 5.9 |
| `ref-q11` | 54.389 | 53.676 | - | - | 0.90 | 60.5 | 55.7 | 6.0 |
| `krapfli7-e1` | 192.6 | 189.1 | - | - | 0.26 | 137.8 | 55.0 | 5.8 |
| `krapfli7-e5` | 504.3 | 500.4 | - | - | 0.10 | 164.4 | 56.3 | 5.8 |
| `krapfli7-e10` | 2255.4 | 2249.5 | - | - | 0.02 | 286.3 | 55.1 | 5.8 |

## Per-category results

Each cell is `aggregate gain over baseline (median per-file gain)`; the second table has bytes.

| category | files | `ref-q11` | `krapfli7-e1` | `krapfli7-e5` | `krapfli7-e10` |
|---|---|---|---|---|---|
| css | 38 | +0.006% (+0.000%) | +2.671% (+2.429%) | +3.156% (+2.886%) | +3.586% (+3.252%) |
| font | 12 | +0.000% (+0.000%) | +2.132% (+1.608%) | +2.634% (+2.253%) | +3.320% (+2.891%) |
| html | 26 | +0.002% (+0.000%) | +1.801% (+1.505%) | +2.317% (+1.805%) | +2.835% (+1.947%) |
| js | 111 | +0.001% (+0.000%) | +1.436% (+1.573%) | +1.858% (+1.900%) | +2.193% (+2.067%) |
| json | 37 | +0.001% (+0.000%) | +1.458% (+2.364%) | +2.173% (+3.170%) | +2.610% (+3.406%) |
| source | 5 | +0.053% (+0.039%) | +2.764% (+3.646%) | +3.169% (+4.167%) | +3.627% (+4.167%) |
| sourcemap | 20 | +0.001% (+0.000%) | +1.307% (+1.570%) | +1.675% (+1.940%) | +1.751% (+2.377%) |
| svg | 26 | +0.052% (+0.000%) | +3.779% (+4.817%) | +4.220% (+5.072%) | +4.799% (+5.322%) |
| text | 1 | +0.000% (+0.000%) | +1.849% (+1.849%) | +2.852% (+2.852%) | +3.228% (+3.228%) |
| wasm | 16 | +0.000% (+0.000%) | +3.223% (+2.752%) | +4.172% (+3.511%) | +4.912% (+3.828%) |
| xml | 10 | +0.012% (+0.012%) | +1.699% (+1.805%) | +1.978% (+1.988%) | +2.065% (+2.094%) |

| category | `ref-q11-cli` bytes | `ref-q11` bytes | `krapfli7-e1` bytes | `krapfli7-e5` bytes | `krapfli7-e10` bytes |
|---|---|---|---|---|---|
| css | 225,876 | 225,863 | 219,843 | 218,747 | 217,776 |
| font | 1,137,205 | 1,137,202 | 1,112,960 | 1,107,247 | 1,099,447 |
| html | 323,754 | 323,749 | 317,922 | 316,254 | 314,575 |
| js | 3,055,367 | 3,055,351 | 3,011,488 | 2,998,587 | 2,988,354 |
| json | 1,671,682 | 1,671,671 | 1,647,305 | 1,635,363 | 1,628,045 |
| source | 5,680 | 5,677 | 5,523 | 5,500 | 5,474 |
| sourcemap | 585,734 | 585,727 | 578,080 | 575,921 | 575,477 |
| svg | 17,463 | 17,454 | 16,803 | 16,726 | 16,625 |
| text | 6,382 | 6,382 | 6,264 | 6,200 | 6,176 |
| wasm | 3,964,143 | 3,964,142 | 3,836,386 | 3,798,748 | 3,769,405 |
| xml | 40,090 | 40,085 | 39,409 | 39,297 | 39,262 |


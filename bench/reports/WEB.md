# Web asset benchmark (snapshot 7)

This is the larger benchmark on files that sites actually serve precompressed. The corpus is the
`web` split of `corpus/manifest.toml`: 1,986 files, 385 MB uncompressed, taken from 414 pinned npm
packages and versioned documentation archives (see `corpus/README.md`). The baseline is the
unmodified Google Brotli 1.2.1 command-line tool at quality 11. Snapshot 7 is the build after the
second performance round; its output bytes are identical to snapshot 6.

Tool-generated tables: [`web-e1e5.md`](web-e1e5.md) (all files) and
[`web-sample300.md`](web-sample300.md) (timing sample).

## Size, all files

1,982 files are compared. Four files are left out because they duplicate files in the older
corpus and were recorded under the older names.

| Encoder | Compressed bytes | Aggregate saving | Median | 10th percentile | 90th percentile | Largest |
|---|---:|---:|---:|---:|---:|---:|
| stock q11 | 81,709,061 | 0.00% | 0.00% | | | |
| krapfli effort 1 | 79,892,501 | 2.22% | 2.03% | 1.13% | 5.10% | 13.51% |
| krapfli effort 5 | 79,373,045 | 2.86% | 2.47% | 1.37% | 5.81% | 14.41% |

Every file was strictly smaller than stock at both efforts. There were no failures, every output
decoded to its input with the reference decoder, and no file grew from effort 1 to effort 5.

## By file type

Median saving, with the aggregate in parentheses.

| Type | Files | Effort 1 | Effort 5 |
|---|---:|---:|---:|
| SVG | 157 | 4.91% (2.70%) | 5.41% (3.84%) |
| Plain text | 9 | 3.75% (6.95%) | 4.71% (8.31%) |
| WebAssembly | 89 | 2.79% (2.93%) | 3.52% (3.76%) |
| JSON | 235 | 2.54% (1.93%) | 3.28% (2.68%) |
| XML | 39 | 2.23% (1.94%) | 2.64% (2.36%) |
| Fonts (TTF, OTF) | 78 | 1.79% (2.24%) | 2.54% (3.06%) |
| CSS | 234 | 2.09% (2.76%) | 2.51% (3.28%) |
| TypeScript declarations | 59 | 1.80% (1.14%) | 2.05% (1.41%) |
| JavaScript | 787 | 1.65% (1.72%) | 2.01% (2.14%) |
| Source maps | 98 | 1.53% (1.25%) | 1.98% (1.58%) |
| HTML | 197 | 1.63% (1.86%) | 1.91% (2.20%) |

## By file size

| Uncompressed size | Files | Effort 1 median | Effort 5 median |
|---|---:|---:|---:|
| under 4 KB | 690 | 3.58% | 4.12% |
| 4 to 16 KB | 329 | 1.74% | 2.12% |
| 16 to 64 KB | 346 | 1.40% | 1.70% |
| 64 to 256 KB | 332 | 1.49% | 1.82% |
| 256 KB to 1 MB | 194 | 1.86% | 2.32% |
| over 1 MB | 91 | 2.20% | 2.87% |

Small files gain the most in relative terms. In absolute terms a 3.6% saving on a 1 KB compressed
file is a few dozen bytes.

## CPU cost and effort 10 (300-file sample)

The full run above was timed while the machine was overloaded, and some baseline timings were
reused from that period, so its timings are not used. A random sample of 302 files (49 MB, files up
to 4 MiB) was run again on a quiet machine with six jobs and no cached results.

| Encoder | Aggregate saving | Median saving | CPU cost (sum) | CPU cost (geometric mean) | Peak memory |
|---|---:|---:|---:|---:|---:|
| krapfli effort 1 | 2.19% | 1.98% | 3.5x | 5.2x | 0.14 GB |
| krapfli effort 5 | 2.85% | 2.41% | 9.3x | 11.4x | 0.17 GB |
| krapfli effort 10 | 3.38% | 2.68% | 41.7x | 35.7x | 0.30 GB |

The sample's savings at efforts 1 and 5 match the full run closely, so the sample is
representative. No file grew from effort 5 to effort 10. The geometric mean is higher than the sum
ratio at low effort because small files carry a fixed start-up cost that the stock encoder does not
have.

## Reading the result

- On real web assets krapfli is always smaller than stock quality 11, by about 2% at the median
  for effort 1 and about 2.5% for effort 5.
- Savings are larger than on the classic compression corpora (held-out medians of 1.42% and 1.82%),
  mostly because web builds contain many small files.
- The original 3% median target is met for SVG, WebAssembly, JSON, plain text, and files under 4 KB.
  It is not met for JavaScript, CSS, HTML, or the corpus as a whole.
- Effort 10 adds about 0.3 points of median for more than four times the CPU of effort 5.

## Caveats

- One machine, one CPU architecture (Apple M5), each file timed once.
- The corpus is mostly library distribution files from npm. Application bundles produced by a real
  site build may differ, for example in how much minified code they contain.
- WOFF2 fonts are excluded because they are already Brotli compressed, and files above 16 MB are
  excluded.

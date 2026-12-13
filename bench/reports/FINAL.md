# Final benchmark summary (snapshot 6)

Snapshot 6 is commit `aea09e6`. The numbers come from experiment E-007 in `docs/development/EXPERIMENTS.md`.
The baseline is `ref-q11-cli`: the unmodified Google Brotli 1.2.1 command-line tool at quality 11
with its default window. Both stock baselines were timed in the same batch as krapfli, on an
Apple M5 with six concurrent jobs. Effort 10 was measured only on files up to 4 MiB.

The larger benchmark on real web assets is in [`WEB.md`](WEB.md).

Full per-file tables:

- [`final-dev-e1e5.md`](final-dev-e1e5.md) and [`final-dev-e10.md`](final-dev-e10.md)
- [`final-heldout-e1e5.md`](final-heldout-e1e5.md) and [`final-heldout-e10.md`](final-heldout-e10.md)

## Size against CPU cost

Each row is one operating point. "CPU cost" is total compression CPU time divided by the stock
encoder's total on the same files. The geometric mean is over per-file ratios.

| Split | Encoder | Files | Aggregate saving | Median saving | CPU cost (sum) | CPU cost (geometric mean) |
|---|---|---:|---:|---:|---:|---:|
| Dev | stock q11 | 105 | 0.00% | 0.00% | 1.0x | 1.0x |
| Dev | krapfli effort 1 | 105 | 2.43% | 1.54% | 4.5x | 4.2x |
| Dev | krapfli effort 5 | 105 | 3.20% | 1.99% | 12.2x | 10.4x |
| Dev, up to 4 MiB | krapfli effort 10 | 95 | 2.74% | 2.31% | 42.6x | 32.8x |
| Held-out | stock q11 | 72 | 0.00% | 0.00% | 1.0x | 1.0x |
| Held-out | krapfli effort 1 | 72 | 2.80% | 1.42% | 4.3x | 4.1x |
| Held-out | krapfli effort 5 | 72 | 3.86% | 1.82% | 11.9x | 10.2x |
| Held-out, up to 4 MiB | krapfli effort 10 | 63 | 7.46% | 1.94% | 40.7x | 31.9x |

The effort 10 rows cover a smaller file set than the other rows, so their aggregate savings are
not comparable with the effort 1 and effort 5 rows. The held-out effort 10 aggregate is dominated
by one synthetic file (`counter-u32-1m`); without it the aggregate is 1.96%.

## Reading the frontier

- Every effort level is on the frontier in the weak sense: no file gets larger as effort rises,
  and no krapfli output is larger than the stock output.
- The first 4x of CPU buys about 1.4 to 1.5 points of median saving. Going from 4x to 12x buys
  about 0.4 points more. Going from 12x to about 40x buys 0.1 to 0.3 points more.
- Effort 5 is the best trade for most uses. Effort 10 is worth its cost only when bytes are
  served many times and compression happens once.
- The project target of a 3% median saving is not met. Held-out medians are 1.42%, 1.82%, and
  1.94% at efforts 1, 5, and 10.
- Decompression speed and decoder memory are unchanged within measurement noise (about 370 MB/s
  for every encoder on the held-out split), because the output is ordinary Brotli.
- Peak compression memory was 1.16 GB at most.

## Caveats

- The held-out split is not fully clean. One held-out file duplicates a dev file, and 23 held-out
  files appeared in tuning runs on December 11, 2026. Excluding them, held-out medians are about
  1.40%, 1.76%, and 1.92% (see `docs/AUDIT_FINAL.md`).
- Each file was timed once, with six jobs running at the same time, so individual timings carry
  noise. The ratios above use sums and geometric means to reduce it.
- All measurements are from one machine and one CPU architecture.

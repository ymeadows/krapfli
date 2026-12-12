# krapfli research log

Each entry states a hypothesis, what was changed, how it was measured, and the verdict.
Unsuccessful experiments stay in the log.

## D-001: Architecture decision (December 11, 2026)

**Decision.** krapfli is built around an intermediate representation (IR) of a Brotli
stream: commands, literals, block splits, context modes, context maps, distance
parameters, and optional prefix codes. Any valid RFC 7932 stream can be parsed into the
IR, the IR can be interpreted back to bytes, and the IR can be serialized to a stream.
Optimizers are IR to IR transformations whose benefit is measured in exact serialized bits.

**Why not a faithful Rust port of the C quality 11 pipeline.** The baseline does not need
to match the C encoder byte for byte, and krapfli may call the unmodified C encoder for
the baseline. Seeding from the C encoder's quality 11 stream gives three things at once:

1. A guarantee that the result is never larger than the baseline (keep the smaller).
2. A strong starting cost model for krapfli's own optimal parser (the real symbol
   statistics, block structure, and context maps of a good encoding).
3. `--recompress` for free, since any existing .br file is just another seed.

It also keeps the Rust code small, pure, and verifiable, which matters for the Anneal and
Lean proof targets, and lets every optimization be measured in isolation against true bit
counts instead of estimated entropy.

**Risks.** Optimizers that only polish a q11 parse may get stuck near its local optimum.
Mitigation: krapfli's own parser regenerates the full command sequence from scratch under
the learned cost model, so the seed influences only the initial statistics.

## E-001: First end-to-end pipeline versus reference quality 11 (December 11, 2026)

**Hypothesis.** Re-parsing a quality 11 stream with a cost model taken from its real
statistics (block types, literal contexts, actual distance parameters), tracking several
distance-cache states per position, offering all 121 dictionary transforms, and alternating
with an entropy-stage optimizer scored in exact bits, beats reference quality 11.

**Setup.** krapfli at commit 9384c3c (binary snapshot `third_party/build/krapfli-snap1`).
Dev split, files up to 4 MB (94 files, 30,840,536 bytes). Baseline `ref-q11` (stock
Brotli 1.2.1, quality 11, lgwin 22). `krapfli-e1` uses a single seed (q11, lgwin 22) so its
gain is purely algorithmic. `krapfli-e10-w22` caps windows at 22 bits for the same reason.
Every output was decoded by the unmodified reference decoder and compared byte for byte.
Results: `bench/results/exp1-dev-small.json`, report `bench/reports/exp1-dev-small.md`.

**Result.**

| encoder | bytes | aggregate gain | median gain | files improved | worse | CPU s |
|---|---:|---:|---:|---:|---:|---:|
| ref-q11 | 6,569,507 | 0 | 0 | | | 26 |
| krapfli-e1 | 6,476,933 | 1.409% | 1.170% | 87 of 94 | 0 | 145 |
| krapfli-e10-w22 | 6,427,188 | 2.166% | 1.721% | 87 of 94 | 0 | 2,464 |

By category at effort 10 (aggregate): binary 8.5%, repetitive 6.4%, wasm 4.6%, xml 3.1%,
json 2.7%, css 2.6%, html 2.3%, svg 2.3%, text 2.1%, font 1.8%, js 1.3%, source 1.2%,
incompressible 0%.

**Verdict.** Retained. The proof-of-concept target (1%) is met on the dev split with a
single seed. The 3% target is not met yet. Seven files are unchanged (random, tiny).

**Open issues.**

- Decompression throughput: the harness reports 70 to 72 MB/s for krapfli output versus
  134 MB/s for ref-q11. The ref-q11 numbers were cached from an earlier, quieter run and
  the small files are dominated by process start-up, so this is not a valid comparison yet.
  It must be measured properly (same load, in-process timing) because more block switches
  and more prefix trees can slow the decoder. The requirement is at most a 10% regression.
- Effort calibration: effort 1 costs about 5.5 times the CPU of quality 11 and effort 10
  about 95 times, so the presets are roughly one notch too expensive for their names.
- JavaScript and source code gain the least.
- Held-out split not run yet.

### E-001 held-out result (December 11, 2026)

Same binary and settings on the held-out split, files up to 4 MB (62 files, 32,548,590
bytes). Results: `bench/results/exp1-heldout-small.json`. Zero failures, zero files worse
than ref-q11.

| encoder | all files: bytes (gain) | median gain | excluding synthetic: bytes (gain) | median |
|---|---:|---:|---:|---:|
| ref-q11 | 5,379,957 | | 4,735,290 | |
| krapfli-e1 | 4,962,003 (7.769%) | 1.027% | 4,682,879 (1.107%) | 1.023% |
| krapfli-e10-w22 | 4,935,061 (8.270%) | 1.650% | 4,650,295 (1.795%) | 1.640% |

The all-files aggregate is dominated by one synthetic file (`synthetic/counter-u32-1m`:
370,835 bytes at q11 versus 7,080 at effort 1), so the honest headline is the median and the
aggregate without synthetic files: about 1.1% at effort 1 and 1.8% at effort 10 on held-out
data, versus 1.5% and 2.2% on the dev split with the same exclusion. Held-out gains are a
little lower than dev gains, which is expected, and the ordering of categories is similar.

**Defect found.** Effort 10 is not monotone in effort: `synthetic/counter-u32-1m` is 13,311
bytes at effort 10 but 7,080 at effort 1, and four tiny files are 2 bytes larger at effort
10. The higher-effort search lands in a different local optimum. Fix in progress: higher
effort levels must start from, or at least compare against, the lower-effort result.

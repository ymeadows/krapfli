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

## D-002: Owner decisions before publication (December 13, 2026)

The project owner made these decisions after the requirements audit of December 13, 2026.

1. **Size target.** The original goal of a 3% median saving over stock quality 11 is not met
   and is replaced by the measured results: on 1,982 real web assets the median saving is
   2.03% at effort 1, 2.47% at effort 5, and 2.68% at effort 10 (302-file sample), and on the
   classic held-out corpora it is 1.4% to 1.9%. The 3% figure is met only for SVG, WebAssembly,
   JSON, and files under 4 KB. The README states the measured figures.
2. **Coverage thresholds.** The thresholds are set to realistic values that allow for code
   that is hard or impossible to reach in tests (defensive error branches). The original
   figures (95% lines, 90% regions, 100% functions, 100% of lines in critical modules) remain
   the long-term goal and are pursued once they are realistic. Measured on December 13, 2026:
   97.82% lines, 95.01% regions, 97.98% functions, lowest critical module 96.77%. Enforced
   floors: 95% lines, 90% regions, 97% functions, 96% lines in each critical module.
3. **Mutation testing of `krapfli-opt`.** Run on the most changed files only for now. A full
   run is left to the manual workflow.
4. **Windows.** Not supported yet. It is a future item.
5. **Supply chain and hygiene checks.** A secrets scan, SPDX license headers, a cargo-geiger
   report, and `cargo vet` are all required.
6. **Repository.** The home is `https://github.com/ymeadows/krapfli`. The full git history is
   published as it is. The design documents, audits, and quality baseline stay in the
   repository. The session log `PROGRESS.md` is removed.
7. **Contacts.** Security reports use GitHub private vulnerability reporting, with response
   times stated as targets. Conduct reports go to opensource@ymeadows.com.
8. **Registries.** Names on crates.io and npm will be reserved and published later by the
   owner. Nothing is published yet.

## D-003: A C interface, and `unsafe` in it (December 22, 2026)

`krapfli-ffi` lets C and C++ programs call krapfli in memory. The first user is lzbench, which
calls every codec that way. A C interface has to accept raw pointers, so it cannot forbid
`unsafe`. Checked against the conditions for an exception in PROJECT_REQUIREMENTS.md:

- Justification: there is no safe way to read a buffer that a C program owns.
- Isolation: the `unsafe` code is in `crates/krapfli-ffi/src/abi.rs` only. The released
  `krapfli` binary does not contain the crate.
- Miri: clean on December 22, 2026, and a job in `extended.yml`. The tests that compress are
  skipped there because they take too long; compression and decompression share the `unsafe` code.
- Anneal proof: none. The code is sound only if the caller passes valid pointers and sizes, and
  that is a promise about C code, which a proof about the Rust code can only assume.

The pipeline moved from `krapfli-cli` to the new crate `krapfli-encoder`, so that the C interface
does not contain the command line, file, and signal code. Its output did not change.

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
- Held-out split: not run in this round; see the E-001 held-out result below.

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

## E-002: snapshot 2 against the stock command line (December 12, 2026)

**Binary.** `third_party/build/krapfli-snap2/krapfli`, built from commit `e96d202`. Changes
since E-001: the first seed is byte-identical to stock `brotli -q 11`, the entropy stage is
3.7 to 5 times cheaper, each effort tier tries every candidate of the lower tiers, the
meta-block merge and split stage, and header-aware prefix codes on the final stream.

**Baseline.** `ref-q11-cli` (stock `brotli -q 11`: smallest covering window, capped at 24
bits) is the primary baseline. `ref-q11` is the 22-bit library default.

**Setup.** `--threads 1`, 4 benchmark jobs in parallel, while two test agents shared the
machine, so CPU seconds are indicative only. Every output was decoded by the reference
decoder and compared. Zero failures in all four runs. Zero files larger than either baseline.
Results: `bench/results/exp2-*.json`.

Effort 1, all files except `enwik8`:

| split | files | ref-q11-cli | krapfli2-e1 | gain | median gain | gain excluding synthetic | CPU s (ref / krapfli) |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 105 | 44,372,088 | 43,342,202 | 2.321% | 1.396% | 2.391% | 264 / 1,505 |
| held-out | 72 | 35,188,443 | 34,343,859 | 2.400% | 1.202% | 1.454% | 249 / 1,225 |

Effort 1 and effort 10, files up to 4 MB:

| split | files | ref-q11-cli | e1 (gain, median) | e10 (gain, median) | excluding synthetic: e1 / e10 | CPU s ref / e1 / e10 |
|---|---:|---:|---:|---:|---:|---:|
| dev | 95 | 6,569,542 | 6,468,210 (1.542%, 1.392%) | 6,421,351 (2.256%, 2.054%) | 1.911% / 2.802% | 31 / 168 / 2,478 |
| held-out | 63 | 6,261,737 | 5,849,836 (6.578%, 1.210%) | 5,798,030 (7.405%, 1.776%) | 1.228% / 1.889% | 44 / 204 / 2,733 |

Dev gain at effort 1 by category: tiny 5.26%, repetitive 4.87%, wasm 3.34%, binary 2.67%,
css 2.04%, text 1.93%, xml 1.89%, json 1.77%, svg 1.62%, html 1.51%, font 1.48%,
source 1.07%, js 1.04%, synthetic 0.30%, incompressible 0.00%.

**Reading.**
- Against the stronger baseline, the honest held-out numbers are a median of 1.2% at effort
  1 and 1.8% at effort 10 (1.2% and 1.9% in aggregate without synthetic files). The held-out
  aggregate that includes synthetic files is dominated by one counter file and should not be
  quoted.
- Compared with E-001 the dev median at effort 10 rose from 1.72% to 2.05%, and held-out
  from 1.64% to 1.78%. The 3% target is not reached on held-out data.
- Effort is now monotone on every file in both splits.
- Effort 1 costs about 5 to 6 times the CPU of quality 11 and effort 10 about 60 to 80
  times. The entropy stage got cheaper, but the meta-block stage, the effort guard, and the
  final code search spent most of the savings.
- Peak memory at effort 1 reached 2.7 GB on the largest dev file (338 MB for the reference
  encoder). This needs a budget and a fix.
- JavaScript and source code still gain the least (about 1%).

## E-003: snapshot 3 with recalibrated tiers (December 12, 2026)

**Binary.** `third_party/build/krapfli-snap3/krapfli`, built from commit `36e4b7c`. Changes
since E-002: sliding match window and segmented DP, faster parser with 8 starts at effort
1, seeded restarts, bounded prefix code search, chained effort tiers (1, 5, 10), derived and
deduplicated seeds, verified functions on the decode path.

**Setup.** Same as E-002: `--threads 1`, baseline `ref-q11-cli` (stock `brotli -q 11`),
3 benchmark jobs in parallel on a shared machine, so CPU ratios are indicative. Zero failures
in all four runs. No output is larger than stock `brotli -q 11`. Sizes are monotone in effort
on every file. Results: `bench/results/exp3-*.json`.

All files except `enwik8`:

| split | files | effort | bytes | aggregate gain | median gain | CPU vs q11 | peak RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 105 | 1 | 43,292,657 | 2.433% | 1.544% | 4.6x | 957 MB |
| dev | 105 | 5 | 43,003,064 | 3.085% | 1.945% | 12.6x | 1,179 MB |
| held-out | 72 | 1 | 34,202,443 | 2.802% | 1.421% | 3.7x | 942 MB |
| held-out | 72 | 5 | 33,878,810 | 3.722% | 1.735% | 10.5x | 1,096 MB |

Files up to 4 MB:

| split | files | effort | bytes | aggregate gain | median gain | CPU vs q11 |
|---|---:|---:|---:|---:|---:|---:|
| dev | 95 | 1 | 6,452,346 | 1.784% | 1.544% | 3.4x |
| dev | 95 | 5 | 6,426,832 | 2.172% | 1.945% | 9.7x |
| dev | 95 | 10 | 6,407,288 | 2.470% | 2.185% | 19.9x |
| held-out | 63 | 1 | 5,841,707 | 6.708% | 1.416% | 2.8x |
| held-out | 63 | 5 | 5,818,947 | 7.071% | 1.733% | 8.2x |
| held-out | 63 | 10 | 5,801,428 | 7.351% | 1.872% | 17.6x |

**Reading.**
- Held-out medians: 1.42% at effort 1, 1.73% at effort 5, 1.87% at effort 10. In E-002 they
  were 1.20% at effort 1 and 1.78% at effort 10, at about 5x and 62x the CPU. So effort 1
  gained about 0.2 points while getting cheaper, and effort 10 gained about 0.1 points at
  less than a third of the CPU.
- The held-out aggregate for small files is dominated by one synthetic counter file. Quote
  medians.
- Effort 1 is one file larger than the 22-bit library default (`ref-q11`) in each split.
  This is the documented trade: effort 1 guarantees against stock `brotli -q 11` only.
  Efforts 5 and 10 are never larger than either baseline.
- Peak memory at effort 1 fell from 2.7 GB to under 1 GB on the largest files.
- The 3% median target is still not met. A headroom analysis is in progress.

## E-004: headroom accounting (December 12, 2026)

**Question.** Tuning stalled near a 2% median. Which component could supply the missing
point toward 3%?

**Method.** 12 dev files at the effort 10 result, each a single meta-block. Actual bits per
component from `serialize_detailed` with the strongest options. Lower bounds are empirical
entropies with ideal fractional code lengths and free headers, with the parse held fixed.
Tools: `crates/krapfli-opt/examples/headroom.rs`, `fixed_parse.rs`, `restart_eval.rs`.

**Where the bits go** (median share of file bits): distance extra bits 29.2%, command
symbols 22.3%, literal payload 18.7%, distance symbols 18.0%, insert and copy extra bits
2.6%, all headers 1.9%. Extra bits (36.6% in total) are fixed by the parse.

**Findings.**
- With the parse fixed, modeling has converged. Running the entropy stage at level 100
  twice on the effort 10 parse gains 0.00% median and at most 0.13%.
- The optimistic free-header gap is 5.3% of file bits, but about 0.7 points of it is Huffman
  integer loss that prefix codes cannot remove, about 2 points is literal clustering that can
  only be won by paying for more trees, and the rest is header bits that cannot all vanish.
- Of the effort 10 gain over q11, about 0.5 points come from the entropy stage and
  serialization and about 1.4 points from the parse.
- Parse search saturates: effort 100 adds 0.17 points median over effort 10 at about 5 times
  the CPU, and effort 1000 adds 0 to 0.3 points more at about 6,000 times q11 CPU.

**Kept from this round.** A code-length "kick" restart (reparse under the integer code
lengths of the converged statistics) and meta-block cut candidates at block-type
boundaries. On 31 dev files the median went from 1.80% to 1.90% at effort 5 at the same
CPU, and from 1.95% to 1.99% at effort 10 with CPU rising from about 23x to about 36x q11.

**Conclusion.** A 3% median over stock `brotli -q 11` is not reachable with this
architecture inside the Brotli format. The estimated ceiling is about 2.2% to 2.4% median at
extreme CPU. This estimate comes from dev files and one analysis; it was
not independently reviewed when written; see E-005 for the review.

## E-005: adversarial review of the E-004 ceiling (December 12, 2026)

A separate reviewer tried to refute E-004 on 20 dev files (21 KB to 445 KB) plus 5 larger
ones, with about 290 pipeline runs. Tools are in `crates/krapfli-opt/examples/`
(`seed_eval`, `basin_eval`, `ir_check`, `tree_eval`, `split_eval`, `labels_eval`).

**Result.** Not refuted. Taking the best verified stream per file over every experiment
moves the median from 2.00% to 2.18% over stock `brotli -q 11`. The ceiling estimate of
about 2.2% to 2.4% stands.

| Attack | Finding | Verdict |
|---|---|---|
| 10 alternative seeds through the full pipeline | median 0.06% better than the q11 seed; outliers up to 3.3% (`world-atlas` JSON from a q5 seed) | supports the median claim; shows basin problems on outliers |
| Repeat-distance chains, more cache labels | chain rewrites gain about 0.015%; 64 labels gain 0 to 0.44% at very high CPU | supports |
| 2x and 4x literal trees with true header cost | worse on 17 of 20 files; one file gains 0.47% from better clustering | supports |
| Forced splits into 2, 4, 8 meta-blocks | worse on homogeneous files; `kennedy.xls` gains 1.3% at 8 pieces although 2 pieces lose | supports; split search misses non-greedy splits |
| Baseline fairness | the C encoder parameter search never beats krapfli effort 10 on any of 105 dev files | supports |
| Avoidable waste in our streams | no duplicate trees; recoding cached distances as short codes is worse on every file | no bugs |

**Follow-ups worth implementing** (help the tail and the aggregate, not the median):
split search that tries 4 and 8 pieces directly, basin restarts (minimum copy length 4 and
8, and a second pass from a q5 or q10 seed at effort 10 and above), and an agglomerative
literal clustering candidate.

## E-006: fixing the search failures found in E-005 (December 12, 2026)

**Question.** E-005 found a tail of files that lose 0.5% to 3.3% to search failures. Which
of the proposed fixes pay for their CPU, and what should efforts 5 and 10 run?

**Setup.** 27 dev files: the 20 files of E-005, `kennedy.xls`, `vega-movies.json`,
`countries-mledoze.json`, `UnicodeData-15.1.0.txt`, `world192.txt`, and two large files
(`E.coli`, `silesia/xml`). Release CLI, `--threads 1`, user plus system CPU, 4 jobs in
parallel on a shared machine, baseline stock `brotli -q 11`. Every output was decoded by the
reference decoder and compared. Each item was measured alone at effort 10 against the
same binary without it. CPU in this setup varies by up to 25% between runs, so the final
comparison reran the old binary right after the new one.

**Items at effort 10** (aggregate byte change over the 27 files; CPU change of the effort 10
run):

| item | bytes | CPU | files that changed | verdict |
|---|---:|---:|---|---|
| literal clustering from scratch (Shannon cost, K = 1x and 2x the tree count, Lloyd) | -0.017% | +1% | `vega-flights-5k` -0.81%, 3 more small gains | effort 10 and up |
| quality 10 basin seed, screened at level 1 whatever its size | -0.015% | +13% | `world-atlas` -2.53%, `vega-cars`, `bib` | effort 10 and up |
| code-length kick restart (removing it) | +0.008% | -15% | median -0.03 points | from effort 11 only |
| K-piece splits (K = 4, 8; even and block-boundary cuts; 2% literal divergence screen) | -0.025% | +12% | `kennedy.xls` -1.42% only | from effort 11 |
| basin restarts, minimum match length 8 and 4 | -0.053% | +48% | 9 files, `world-atlas` -2.32% | from effort 11 |
| one basin restart (length 8) in place of the kick | -0.017% | +24% | | rejected |

Rejected without a full run: a quality 5 seed. Screened at level 1 it never beat the quality
11 seed on any of the 27 files, so screening cannot select it, and always running the full
chain on it would double the CPU. The level-1 screen of the K-piece cut sets does not predict
the outcome (on `kennedy.xls` every cut set screened 1.4% worse than the whole block and won
1.3% after full re-optimization), so it only chooses among cut sets. The literal divergence
screen keeps homogeneous text and JSON at no cost but passes minified JavaScript and CSS,
which then cost 60% to 80% more without a gain.

**Tiers.** Efforts 1 and 5 are unchanged (byte-identical on all 27 files). Effort 10 drops
the kick (back to a perturbation restart) and gains the literal clustering candidate and the
quality 10 basin seed. Effort 11 and up keep the kick and add the K-piece split stage and
basin restarts at lengths 8 and 4.

| effort | aggregate gain (before / after) | median gain (before / after) | CPU vs q11, sum (before / after) |
|---:|---:|---:|---:|
| 1 | 1.568% / 1.568% | 1.595% / 1.595% | 3.7x / 3.9x (same bytes, noise) |
| 5 | 1.877% / 1.877% | 2.357% / 2.357% | 12.7x / 12.2x (same bytes, noise) |
| 10 | 2.097% / 2.121% | 2.655% / 2.623% | 32.4x / 36.1x (back-to-back runs) |

The median of per-file CPU ratios at effort 10 rose from 35.7x to 44.9x: on small files the
level-1 screen of the basin seed is a larger share of the work.

**Reading.** The fixes help the tail as E-005 predicted (`world-atlas` -2.5% and
`vega-flights` -0.7% at effort 10; `kennedy.xls` -1.4% from the K-piece stage, now at effort
11 and up) but not the median. `world-atlas` reaches 16,953 bytes at effort 100. The kick restart, which
raised the effort 10 median by 0.03 to 0.04 points, was the least efficient item measured.

### E-006 full-corpus result: snapshots 4 and 5 (December 12, 2026)

Snapshot 4 is commit `e481bef` (`third_party/build/krapfli-snap4/krapfli`). Snapshot 5 is
commit `48a7d25` (`third_party/build/krapfli-snap5/krapfli`) and differs only at effort 6 and
up. Baseline is stock `brotli -q 11` (`ref-q11-cli`). Efforts 1 and 5 ran on every file;
effort 10 ran on files up to 4 MB. All runs used `--threads 1` with 6 parallel jobs. CPU is
user plus system time relative to the baseline, summed over files. Result files are
`bench/results/exp4-*` and `bench/results/exp5-*`.

| split | effort | snapshot | files | total bytes | aggregate gain | median gain | CPU vs q11 |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 1 | 4 | 105 | 43,292,657 | 2.433% | 1.544% | 4.8x |
| dev | 5 | 4 | 105 | 42,953,168 | 3.198% | 1.985% | 13.0x |
| dev | 10 | 4 | 94 | 6,389,584 | 2.739% | 2.344% | 55.5x |
| dev | 10 | 5 | 94 | 6,389,740 | 2.737% | 2.344% | 46.4x |
| held-out | 1 | 4 | 72 | 34,202,443 | 2.802% | 1.421% | 4.3x |
| held-out | 5 | 4 | 72 | 33,830,366 | 3.859% | 1.816% | 12.3x |
| held-out | 10 | 4 | 62 | 4,915,494 | 8.505% | 1.981% | 45.2x |
| held-out | 10 | 5 | 62 | 4,915,497 | 8.505% | 1.981% | 42.0x |

In every run there were zero failures and zero files larger than stock `brotli -q 11`, and
no file grew from effort 1 to 5 or from 5 to 10. Effort 1 is larger than the window 22
library default on one file per split (the documented trade); efforts 5 and 10 never are.
Effort 1 output is byte-identical to snapshot 3 on every file.

**Effort 10 cost.** On the full corpus the effort 10 CPU cost of snapshot 4 was far above the
36x measured on the 27-file sample: when the quality 10 seed won the level 1 screen, the
stock seed also ran the whole chain. Snapshot 5 stops a finalist that is only the best of a
lower seed group at that group's tier. That costs 156 bytes in total on dev and 3 bytes on
held-out (3 files grew, none shrank) and lowers CPU from 55.5x to 46.4x on dev and from 45.2x
to 42.0x on held-out. Against snapshot 3 (19.8x and 18.1x), effort 10 now gains 0.15 points
of median on dev and 0.11 on held-out for more than twice the CPU. Effort 5 is the better
trade for most uses.

**Thread count.** These runs were made before commit `bce969b`. Until that commit the entropy
stage sized its worker pool from the available parallelism whatever `--threads` said, so the
CPU figures here and in E-002 and E-003 include some multi-thread overhead and contention.
Sizes are not affected.

**Reading.** The held-out median is 1.42% at effort 1, 1.82% at effort 5, and 1.98% at effort
10. The 3% median target is not met, which matches the ceiling estimated in E-004 and E-005.

**Audit corrections (`docs/AUDIT_FINAL.md`).** The held-out effort 10 aggregate is 8.5046%,
so it rounds to 8.50%; 77% of those saved bytes come from `synthetic/counter-u32-1m`, and
without it the aggregate is 2.10%. The held-out set is not fully clean: `canterbury/ptt5`
duplicates dev `calgary/pic`, and 23 held-out files were used in tuning runs on December 11.
Without those 24 files the held-out medians are 1.40%, 1.76%, and 1.92% at efforts 1, 5, and
10. The effort 10 cutoff here is 4,000,000 bytes, not the 4 MiB of E-003, which drops
`bible.txt`; with it the held-out effort 10 median is 1.94%. Baseline CPU times came from a
cached run with 3 parallel jobs; a recheck under equal load gave equal or lower ratios.

## E-007: snapshot 6, faster with identical output (December 12, 2026)

Snapshot 6 is commit `aea09e6` (`third_party/build/krapfli-snap6/krapfli`). It contains the
`--threads` fix (`bce969b`), the profile-driven speed-ups (`a044eb3`), and full link-time
optimization. Both baselines were re-run without the cache in the same batch (6 parallel
jobs), which answers the stale-baseline caveat of the final audit. The effort 10 cutoff is
back to 4 MiB. Result files are `bench/results/exp6-*`.

| split | effort | files | total bytes | aggregate gain | median gain | CPU vs q11 (sum) | CPU vs q11 (geometric mean) |
|---|---:|---:|---:|---:|---:|---:|---:|
| dev | 1 | 105 | 43,292,657 | 2.43% | 1.54% | 4.5x | 4.2x |
| dev | 5 | 105 | 42,953,168 | 3.20% | 1.99% | 12.2x | 10.4x |
| dev | 10 | 95 | 6,389,754 | 2.74% | 2.31% | 42.6x | 32.8x |
| held-out | 1 | 72 | 34,202,443 | 2.80% | 1.42% | 4.3x | 4.1x |
| held-out | 5 | 72 | 33,830,366 | 3.86% | 1.82% | 11.9x | 10.2x |
| held-out | 10 | 63 | 5,794,475 | 7.46% | 1.94% | 40.7x | 31.9x |

Every compressed size equals the size from snapshots 4 and 5 on every file the runs share,
so the speed-ups changed no output on the full corpus. Zero failures, zero files larger than
stock `brotli -q 11`, and no file grew when the effort was raised. Effort 1 is larger than
the window 22 library default on one file per split. Without `synthetic/counter-u32-1m` the
held-out effort 10 aggregate is 1.96%. The medians at effort 10 moved slightly (2.34% to
2.31% on dev, 1.98% to 1.94% on held-out) only because the 4 MiB cutoff adds one file per
split. Peak memory was 1.16 GB.

The summed CPU ratio at effort 10 went from 46.4x to 42.6x on dev and from 42.0x to 40.7x on
held-out; the ratios are not directly comparable with E-006 because the baseline timings are
new.

## E-008: web asset benchmark and performance round 2 (December 13, 2026)

**Question.** Do the savings measured on classic corpora hold on files that sites actually serve,
and what did the second performance round change?

**Setup.** New `web` split: 1,986 files, 385 MB, from 414 pinned npm packages and versioned
documentation archives. Snapshot 7 is main after the performance merge. Its output is byte-identical
to snapshot 6 on the 136-run comparison set. Baseline `ref-q11-cli`.

**Result.** Full split, 1,982 files compared: aggregate 2.22% and median 2.03% at effort 1, aggregate
2.86% and median 2.47% at effort 5. Zero failures, zero files equal to or larger than stock, no file
larger at effort 5 than at effort 1. A 302-file random sample timed on a quiet machine: CPU cost
3.5x, 9.3x, and 41.7x by sum (5.2x, 11.4x, 35.7x by geometric mean) at efforts 1, 5, and 10, with
effort 10 at aggregate 3.38% and median 2.68%. Per-type and per-size tables are in
`bench/reports/WEB.md`.

**Performance round 2** (measured by the sub-agent on three files, not re-measured on a corpus):
about 12% less user CPU at effort 5 and 10% at effort 10, flat at effort 1. The gains come from
sharing one match table across optimizer calls, passing known exact costs between steps, tighter
candidate loops in the parser, and a division-free slot computation in the match finder. No unsafe
code was added: the match finder is limited by memory latency, and no other hot spot exceeded
about 5% of the profile.

**Caveats.** The full-split timings were taken on an overloaded machine and are not used. Four web
files duplicate files of the older corpus. The corpus is library distribution files, not the output
of real application builds.

**Decision.** Effort 5 is the default. The 3% median target is met on SVG, WebAssembly, JSON, and
files under 4 KB, and not on the corpus as a whole.

## E-009: small-file speed and size (December 13, 2026)

Question: files under 16 KB are the most common web assets and gain the most. Can they be made
cheaper and smaller?

Profile of 1 to 3 KB inputs before the change: a 1-byte input cost 112 million instructions,
almost all of it building the per-input dictionary index, which applied every transform to
every dictionary word before filtering. Prefix code definitions are 9% of the output bits on
small files (up to 28% for one file) against under 2% on large files, and their search was being
stopped early by a work budget proportional to the block size.

Changes kept:

1. Speed, output unchanged: the dictionary index computes each transformed word's length and
   first three bytes without running the transform and keeps only bodies whose every 3-byte
   substring occurs in the input; three pure prefix code computations are memoized per thread;
   package-merge stops once its merged list repeats. Measured by the sub-agent on 400 files
   under 16 KB, interleaved with the previous binary, all outputs identical: 25% less CPU at
   effort 1, 20% less at effort 5, 15% less at effort 10 (60 files), and 4% less on 40 files of
   64 KB to 1 MB.
2. Size: inputs up to 16 KiB get eight times the code search work budget. On the fixed 300-file
   sample this saves 0.18% of bytes at effort 1 and 0.16% at effort 5, moves the median saving
   over stock from 2.76% to 3.04% (effort 1) and from 3.15% to 3.56% (effort 5), and costs 25%
   to 30% more CPU on those small files, which roughly cancels the speedup above. No file grew
   at effort 1 or 5. At effort 10 one file of 60 grew by one byte against the previous version
   while 37 shrank; it is still no larger than stock. `OUTPUT_EPOCH` is now 2.

Lead's check after merging: workspace tests pass (685), and of 136 frozen comparison runs
against the previous binary, 115 are identical and the differing ones are all inputs under
16 KiB, none larger, all decoding correctly with the stock decoder.

Tried and dropped: two extra parse restarts for small inputs (0.17% smaller at effort 5 for 73%
more CPU), entropy or parse level 10 for small inputs (0.03% to 0.13%, some files larger), and
the quality 10 seed at effort 5 (0.006%). A lesson for future search work: the optimizer's
block cost and the final strongest serialization can rank two streams differently by a byte or
two, so extra search must be accepted on the final serialization.

## E-010: can a safe Rust port replace the vendored C encoder? (December 13, 2026)

Question: the only C code and the only unsafe Rust in the shipped binary are the vendored
Google encoder and its binding (`krapfli-cref`). Do existing safe Rust ports produce the same
bytes at quality 11, so that one could replace it without changing the meaning of "never larger
than stock `brotli -q 11`"?

Method: 456 files (the frozen dev and held-out files under 3 MB plus the 300-file web sample),
each at windows 22 and 24, 912 runs. Reference: the pinned C command line tool (v1.2.1) with
`-q 11 -w W`. Ports: mbrotli 0.5.23 (commit `f0ba888`, one-shot `Compressor::compress`) and
rust-brotli 8.0.4 (`BrotliCompress` with quality 11 and the size hint set).

Results:

| Port | Identical to C | Total bytes (C: 63,427,026) |
| --- | --- | --- |
| mbrotli 0.5.23 | 912 of 912 | 63,427,026 |
| rust-brotli 8.0.4 | 397 of 912 | 63,964,330 (0.85% larger; 291 runs larger, 176 smaller) |

mbrotli was also faster than the C build here on the three files timed (user CPU, window 24):
dickens 8.2 s against 11.6 s, Silesia xml 2.6 s against 4.5 s, alice29.txt 0.09 s against 0.14 s.
Its crate forbids `unsafe` outside tests; its dependencies (`fearless_simd`, `branches`,
`borrowed-buf`, `thiserror`) were not audited.

Conclusion: mbrotli is a viable replacement for the C seed encoder; rust-brotli is not, because
its quality 11 output differs. Not done: windows other than 22 and 24, files over 3 MB, the
quality 10 seed and the encoder parameters krapfli sets beyond quality and window, a dependency
and license audit, and wiring it in. mbrotli pins Brotli v1.2.0 while krapfli vendors v1.2.1;
no difference showed on these inputs. Risks noted in the prior-art survey stand: the project is
a few months old with what looks like one maintainer.

## E-011: krapfli-seed replaces the C seed encoder (December 13, 2026)

Question: following E-010, can mbrotli's encoder be adopted as a krapfli crate, cut down to the
seeds, with output identical to the vendored C encoder v1.2.1 at every seed configuration, so
the release binary no longer needs C code?

What was done: `crates/krapfli-seed` keeps mbrotli 0.5.23's quality 10 and 11 path (about
19,400 of 78,100 lines; PROVENANCE.md has the mapping), with no dependencies: SIMD lanes are
scalar code and the error types are written by hand. The CLI takes every seed from it;
`krapfli-cref` is a dev-dependency (the oracle) and a CLI feature, `cref`.

Byte identity, method: every configuration krapfli can request (quality 11 at windows 10 to
24 with each mode, block size and the size hint, and quality 10 at each window; 300
configurations) against `krapfli_cref::compress` with the same parameters. Results:

| Input set | Configurations | Encodings | Different |
| --- | --- | --- | --- |
| 456 corpus files (the E-010 set), the CLI's own seed configurations | 28 | 1,824 | 0 |
| The 259 of them up to 64 KiB | 145 (modes and block sizes at each window) | 15,420 | 0 |
| The 149 of them up to 8 KiB | all 300 | 44,700 | 0 |
| big.txt (17 MiB), the CLI's configurations at that size | 4 | 4 | 0 |
| Generated inputs (tests/differential.rs), each at all 300 | 300 | 3,000 | 0 |

Two differences were found on the way and fixed. (1) Streaming: C encodes a full input block
as soon as it is filled, so when the input ends exactly on a block boundary the last block is
not marked ISLAST and an empty last meta-block follows; mbrotli held the block back. The
encoder now replays the C call sequence (`api.rs`, `Driver`). (2) Floating point: clang and
GCC contract `a * b + c` into fused multiply-adds on arm64 by default, and Rust never does, so
on one corpus file (a 1 MiB counter, quality 11, window 21) a near-tie in the block splitter
went the other way. The C oracle is now built with `-ffp-contract=off`, which is what x86-64
builds do anyway; the seeds equal strict IEEE C on every platform. Master-only encoder changes
since v1.2.1 that mbrotli tracks do not reach quality 10 or 11 with krapfli's parameters
(PROVENANCE.md, "Upstream master").

Fuzzing: `seed_diff` (both encoders, configuration from the first two bytes, inputs up to
64 KiB, debug assertions and overflow checks on) ran 10 minutes on one core, seeded with 40
conformance files: 27,637 inputs, 1,974 new corpus entries, no panic, no difference, peak 403
MB. The low rate (45 per second) comes from running both encoders at quality 10 or 11 on inputs
of up to 64 KiB.

Coverage (`cargo llvm-cov -p krapfli-seed --release`): 94.99% of lines and 95.35% of
functions, after removing the unused retention code; the floors are 95% and 97%. The uncovered
functions are mostly the explicit flush path (used by mbrotli's stream restart logic; no test
or corpus run reaches it) and error conversions and messages that krapfli's parameter validation
makes unreachable.

The CLI: 134 of 134 frozen comparison runs (efforts 1, 5 and 10, and a memory limit) give the
same bytes as the previous binary. `cargo tree -p krapfli-cli -e normal` has no `krapfli-cref`
or `cc`, and `nm` finds no `BrotliEncoder` symbol in `target/release/krapfli`.

CPU, 20 corpus files (web and npm assets, 6.8 MB in all), `--threads 1`, sum of user time, the
two builds run side by side:

| Effort | C seeds (`cref` build) | krapfli-seed | Change | Output |
| --- | --- | --- | --- | --- |
| 1 | 20.51 s | 17.76 s | -13% | identical (1,966,539 bytes) |
| 5 | 58.92 s | 54.93 s | -7% | identical (1,955,165 bytes) |

Encoder alone, quality 11, window 22, 20 corpus files: C 6.96 s, mbrotli with NEON 3.72 s,
krapfli-seed 4.1 s (scalar lanes, overflow checks on; 3.97 s with them off). Overflow checks first cost 71%,
because of variable shift amounts in the lane helpers; constant shifts and running masks
brought that to 3%.

Peak memory (maximum resident set) is higher on mid-sized inputs. Encoder alone, quality 11,
window 22: 1 MiB 36.6 MB against 28.0 MB for C, 4 MiB 110 MB against 80 MB, 16 MiB 192 MB
against 158 MB; at window 24 on 16 MiB it is lower, 331 MB against 451 MB. The whole CLI
(`--threads 1`): effort 1 at 1, 4 and 16 MiB 82, 259 and 772 MB against 87, 241 and 721 MB;
effort 5 143, 299 and 785 MB against 146, 263 and 877 MB. The allocation sizes match
the C structures; the cause was not isolated. `ENCODER_BYTES_PER_BYTE` (16, measured on C) was
left unchanged; see finding F-1 in `SEED_ENCODER_AUDIT.md`.

Conclusion: adopted. The seeds are byte-identical, the binary has no C code, and compression
is faster. Open: the memory estimate (F-1), mutation testing of the new crate, and porting
any future upstream encoder fix that changes output.

## E-012: krapfli-seed under the full workspace lint table (December 16, 2026)

Question: can the adopted crate drop every lint relaxation, with the same output, and what does
it cost?

What was done: `crates/krapfli-seed` now says `[lints] workspace = true`, and the gate's separate
file-length limit for it (`MAX_SEED_RS_LINES`, 1,150 lines) is gone: every source file in the
crate is at most 600 lines. Library sites under the relaxed lints before the work:
`arithmetic_side_effects` 778, `indexing_slicing` 451, `inline_always` 128, `excessive_nesting`
67, `too_many_arguments` 19, `disallowed_macros` (`debug_assert`) 14, `too_many_lines` 13,
`cognitive_complexity` 4, `float_cmp` 2, `large_stack_arrays` 1, `unreachable` 1. All are now
enforced. Integer arithmetic is `saturating_*` by default and `wrapping_*` only where the C code
means modular arithmetic or a comment states the bound. Indexing goes through iterators, `get`
with an early exit, or the helpers in `src/ix.rs` (a read out of bounds gives the default value,
a write does nothing, a sub-slice is empty). Division and shifts by non-constants are checked.
Long functions were split and argument lists grouped into small structs. All `debug_assert!`
were removed, the 64 KiB stack buffer in `api.rs` became a heap allocation, the `unreachable!`
in `shared/fixed.rs` became a harmless fallback, and the two cast helper modules were unified
into `src/cast.rs`. Loops that could have stalled on a bad value got guards that always advance.

Local exceptions that remain, each with a `reason`: 14 `inline_always` with measured reasons (later cut to 7 after timing each one alone; see
`crates/krapfli-seed/PROVENANCE.md`), 1
`too_many_arguments` on `zopfli_iterate` (grouping its arguments measured 2.7% more
instructions), 2 `float_cmp` (exact comparisons the C source makes), 2 `indexing_slicing` on
compile-time constant tables in `cache_probe.rs`, the cast helpers, and the `disallowed_methods`
allows in `src/checked.rs` plus one `rotate_right(1)`.

Consequence for the security model: where the old code would have panicked, the encoder now does
the nearest harmless thing and keeps going, so a defect would produce a wrong stream instead of a
panic. krapfli decodes every candidate and compares it with the input before using it
(`verify` in `crates/krapfli-encoder/src/pipeline/mod.rs`), so a wrong seed stream is rejected.

Verification: byte-identical to the C encoder on 460 corpus files at the four default seed
configurations (1,840 encodings, 0 different); 262 crate tests pass, including the differential
tests; krapfli's own output is identical on 120 comparison runs (60 files at efforts 1 and 5)
against the build from before the change.

Cost (quality 11, window 22, minimum user seconds on a quiet machine, before and after):

| Input | Before | After | Change |
| --- | ---: | ---: | ---: |
| 4 MiB of English text | 2.53 s | 2.58 s | +2.0% |
| 4 MiB of random bytes | 0.68 s | 0.69 s | +1.5% |
| 16 MiB binary (`silesia/mozilla` prefix) | 12.43 s | 12.35 s | -0.6% |

Peak memory is unchanged (74 MB and 149 MB).

Finding: the hypothesis that saturating arithmetic caused the text slowdown was tested and did not
hold. The cause that could be confirmed is that default-on-miss slice reads compile to selects on
the data path. A second pass did not close the last 2%.

Not done: no mutation testing of `krapfli-seed` (deliberately skipped to protect the machine),
and the `seed_diff` fuzz target was not rerun after this change.

Conclusion: adopted. The crate no longer relaxes any lint, and the price is about 2% CPU on text.

## E-013: does the context map search undercount its work budget? (December 20, 2026)

Question: an unconfirmed lead from mutation testing said the context map search does work that it
does not charge to its budget, so it could run far longer than intended.

Method: every loop in the Search path was mapped to where it charges, and a temporary timing test
compared wall time against units spent on six kinds of 16,384-value maps (the largest the format
allows), at the documented rate of 10 ns per unit.

Result: the lead is mostly wrong.

- Random, sparse, blocky, and run-heavy maps ran at 0.6 to 0.9 times the nominal rate.
- Maps that are one long zero run ran at 2 to 3 times the nominal rate, because the run table
  built in each refine round is not charged.
- After the budget runs out the search stops within 0.1 ms.

A trial charge for the run table fixed the 2 to 3 times case but changed the pinned output bytes
(`tests/serialize_pins.rs`), so it was not applied: the overrun is bounded by the format's map size
and is not worth new output.

Known and deliberate: the Exact baseline (`MapEncoder::plain`) runs outside any budget, up to
about 10 ms for a 16,384-value map, and `meta_block_cost` rebuilds it on every call. A stream with
many tiny meta-blocks that each carry a large map therefore costs CPU that grows linearly with
the number of meta-blocks, with a large constant. This was not tested end to end. The
`max_metablocks` cap bounds it.

Conclusion: no code change.

## E-014: independent review of the mutation testing exclusions (December 20, 2026)

Question: the entries of `exclude_re` in `.cargo/mutants.toml` were written from reviewers'
judgment and never run. Are they right?

Method: each pattern was compared with `cargo mutants --list --no-config`, and every mutant it
matched was applied by hand and tested (`cargo test -p <crate> --all-features`).

Result:

- 10 patterns were too broad. Each also matched a second mutant with the same description that
  existing tests kill. They are now pinned to a line or column, so a pattern that goes stale
  matches nothing and the mutant shows up as missed instead of staying hidden.
- 5 patterns were stale (the code had moved or was gone). Three were pointed at the new file,
  one was removed, and one was replaced.
- No new tests were needed: every mutant a test can kill was already killed.
- Four kept entries are not strictly equivalent and say so in their comments: two tie cases
  that produce a different stream of the same size, a hash collision case, and a temporary file
  name collision case.
- `crates/krapfli-cli/src/fsio/sys_other.rs` (the layer for systems other than Unix) is now
  excluded as a file, because the mutation runners never compile it.

Not verified: the survivors are judged equivalent from reading the code, which is weaker than a
proof. The weakest arguments are noted in the comments.

## E-015: surviving mutants after the first full hosted run (December 21, 2026)

Question: the first hosted mutation runs that reached every crate left `krapfli-opt` at 86.6% and
`krapfli-seed` at 88.4% of viable mutants caught (target: 90%). Which survivors are real gaps?

Method: every surviving mutant was classified. A mutant counts as killed only when a targeted
`cargo mutants` run reports it caught by a new test. A mutant counts as equivalent only when a
targeted run still reports it missed with the new tests in place, a reason is written down, and an
independent reviewer who did not write the tests accepts the reason after reading the code.

Result:

| Crate | Survivors | Killed by new tests | Excluded as equivalent | Left as missed |
| --- | --- | --- | --- | --- |
| `krapfli-opt` | 281 | 180 | 66 | 38 |
| `krapfli-seed` | 265 | 120 | 128 | 17 |
| `krapfli`, `krapfli-cli`, `krapfli-verified` | 44 | 32 | 11 | 1 |

(The `krapfli-opt` row sums to 284 because one mutant moved to two lines after a fix.)

- The review rejected 5 of 209 proposed exclusions (2 wrong, 3 doubtful). Six more were dropped
  because they are equivalent only for the calls the encoder makes, not for the function's
  contract. All of these stay counted as missed.
- Four proposed exclusions were for "delete field" mutants, which `exclude_re` does not apply to
  in cargo-mutants 27; they stay counted as missed.
- The 12 small-crate survivors judged equivalent got their own independent review afterward. It
  accepted 11, which are excluded, and rejected one (`drive` in `krapfli-cli`, which can draw one
  extra progress frame), which stays counted as missed.
- Two surviving `krapfli-cli` mutants were real behavior changes that no test could see. Each
  decision became a small pure function with a direct test (`caller_runs_jobs`, `Info::is_still`).
- One bug was found: `head_len` in `krapfli-opt` counted a final insert-only command twice. The
  encoder never passes that range, so output was not affected. Fixed with a regression test.
- The `krapfli-verified` survivors existed because the cross-check compared `krapfli` with code
  that `krapfli` itself calls. The new tests pin known values.

Third pass (December 22, 2026): the first hosted run in which every shard finished exposed 168
survivors, most of them in files no earlier run had reached. New tests kill 115 of them. Of 41
judged equivalent, a second independent review accepted 35; 32 of those are excluded (the other
3 are "delete field" mutants), and two more are excluded because they sit in non-Unix code that no
supported target compiles. To kill three survivors, the condition that starts the piece search in
`krapfli-opt` became a small pure function (`cuts_pieces`) with a direct test. The same run showed
`prefix/memo.rs` below the coverage line for critical modules because a new test contained lines
that never ran; the test was rewritten. The disputed `best_split` exclusion from the first review
was re-read by column and found sound.

Limits: the excluded mutants are judged equivalent for output; several only change speed or
memory use, and under a deadline a speed change can alter output. The mutants left as missed
mostly need inputs that are impractical in a test (an exact cost tie, a 16 MiB block, a 256 MiB
table, a copy of exactly 16,384 bytes).

Conclusion: adopted. Scores from the hosted run on the resulting code are in
`docs/QUALITY_BASELINE.md` section 3.

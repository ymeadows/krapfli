# Which encoder parameters matter at quality 11

This documents what was measured about the public parameters of the pinned upstream
encoder (google/brotli v1.2.1, commit `db24a98a`), and how that shaped the `ref-best`
parameter search. Every number here comes from a run in this repository; the raw data is in
`results/params-study.json`, `results/canonical-check.json`, `results/baseline-*.json` and the
generated table `reports/params-study.md`.

## Which "stock" baseline

In this document and in `ref-q11`, "stock" means the library default window: `-q 11 -w 22`.
That is not what `brotli -q 11 FILE` does. With no `--lgwin`, the stock CLI picks the smallest
window whose backward limit `2^w - 16` covers the file (at most 24) and passes the file size as
the size hint (`third_party/brotli-upstream/c/tools/brotli.c`, `CompressFiles`). The built-in
encoder `ref-q11-cli` measures that behavior; `ref-q11` measures the library default window.
The two differ in size for many files, so quote which one a number is relative to.

## Method

`native/refenc.c` links the upstream encoder and exposes all ten public parameters
(`BROTLI_PARAM_MODE, QUALITY, LGWIN, LGBLOCK, DISABLE_LITERAL_CONTEXT_MODELING, SIZE_HINT,
LARGE_WINDOW, NPOSTFIX, NDIRECT, STREAM_OFFSET`). It uses `BrotliEncoderCompressStream` with
the whole file in one call, the same path as the stock CLI; with `-q 11 --lgwin 22
--size-hint N` it reproduces `brotli -q 11 -w 22` byte for byte (checked on a sample file).

`uv run krapfli-bench params-study` varies one parameter at a time around the stock
configuration (`-q Q --lgwin 22`) on 17 files spanning 2 KB to 5 MB and many categories
(text, source, JS, CSS, HTML, JSON, SVG, WASM, TTF, XML, binary, DNA), at qualities 11, 10, 9,
7, 5 and 2. For each variant it records the output size and SHA-256 and whether the output
is byte-identical to the stock output. "Honored" below means the output bytes change. The
sample is from the dev split only; the study informs how the search is shaped, it does not
use held-out files.

## Findings at quality 11

Sizes are summed over the 17 study files (stock total 2,456,111 bytes). "Best single change"
is the sum over files of the best saving obtainable by changing only that parameter.

| parameter | honored at q11? | evidence | best single change (files gaining, total bytes, best file) |
|---|---|---|---|
| `quality` | yes | q10 and q9 occasionally beat q11 once other parameters are tuned; q0/q3 win on incompressible data | see search results below |
| `lgwin` | yes, but only below the size the input needs | Every window at least as large as the input needs (`(1<<w)-16 >= n`) gives the same payload; sizes differ by at most 1 byte (stream header is 1, 4 or 7 bits depending on the value) at q10 and q11. A smaller window changes the parse; for 5 of 17 files a window smaller than needed beat every sufficient window | 6 files, 1,308 bytes (0.053%), best 1.18% |
| `lgblock` | yes | 79 of 170 variants change the output. Blocks at least `ceil(log2(n))` are byte-identical (85 of 85 checks). The default (0) is byte-identical to explicit `min(18, lgwin)` (51 of 51 checks at q9..q11) | 11 files, 4,735 bytes (0.193%), best 4.32% (`kennedy.xls`, lgblock 16) |
| `mode` | only `font`, and only through NPOSTFIX/NDIRECT | `text` is byte-identical to `generic` in 102 of 102 comparisons (6 qualities x 17 files). `font` is byte-identical to `generic` with `npostfix=1, ndirect=12` in 17 of 17 files at every quality tested, so font mode adds nothing beyond that one distance setting | 7 files, 2,070 bytes (0.084%), best 2.54% (all explained by npostfix=1, ndirect=12) |
| `size_hint` | no at q10 and q11 | 0 of 102 variants differ at q11 and at q10 (unset, 1, 1048575, 1048576, n, 2^30). At q4..q9 it selects between two tunings at the 1 MiB threshold (34 of 102 variants differ at q5, q7 and q9) | none |
| `disable_literal_context_modeling` | yes at q10/q11, but never helped at q11 | 17 of 17 files change at q11; 0 get smaller. At q10, 1 of 17 gets smaller. At q5..q9 only 1 of 17 changes; ignored below q5 | none at q11 |
| `npostfix` + `ndirect` | yes (q4 and above) | 1,071 of 1,088 legal (npostfix, ndirect) pairs change the output at q11. Ignored below q4 (0 of 1,088 differ at q2) | 16 files, 3,510 bytes (0.143%), best 2.95% |
| `large_window` | accepted, never useful | With lgwin at most 24 the output is 1 byte larger in 4 of 4 files tested and the stock decoder still decodes it. A window above 24 bits needs the large-window bitstream, which the stock decoder rejects without `--large_window`; excluded from the search because it is not a legal input for the reference decoder | none |
| `stream_offset` | yes, but yields a non-standalone stream | Omits the stream header; the reference decoder reports "corrupt input"; excluded | n/a |
| one-shot API | ignores most parameters | `BrotliEncoderCompress` (refenc `--api oneshot`) produced the same size as the streaming output in 4 of 4 files tested | n/a |

Gains per parameter are not additive; they overlap and interact (for example, the best
distance parameters depend on the block size). The search therefore tests combinations.

The generated per-quality table (variants tried, how many change the output, how many are
smaller or larger than stock) is in `reports/params-study.md`. Two reading notes: for `lgwin`
the "output differs" column counts header-bit changes as differences, so use the size
analysis above; and the `size_hint` rows at q4..q9 are the two 1 MiB tunings.

## Equivalence rules used by the search

`search.canonical(cfg, n)` maps a configuration to a representative of its equivalence class
so no class is run twice. The rules, each backed by the source and the measurements above:

1. `mode=text` is `mode=generic`.
2. `mode=font` fixes NPOSTFIX=1 and NDIRECT=12, so explicit distance parameters are dropped.
3. NPOSTFIX/NDIRECT, `mode`, and `lgblock` are ignored below quality 4; literal context
   modeling does nothing below quality 5.
4. `size_hint` is ignored at q10/q11; for q4..q9 only the class (below or at least 1 MiB)
   matters, and an unset hint is the class of the input size.
5. `lgblock` is replaced by the effective block size: the default (0) is `min(18, lgwin)` at
   q9 and above (16 otherwise), explicit values are clamped to 16..24, and anything at least
   `ceil(log2(n))` is equivalent.

`krapfli-bench params-study --check-canonical 120 --files ...` verifies these rules
empirically: 1,440 random configurations (120 each on 12 files from 2 KB to 1 MB, seed
20260101, all qualities) were each compressed as given and as rewritten by `canonical`;
all 1,440 outputs were byte-identical (1,416 of them were actually rewritten). The result is
in `results/canonical-check.json`.

Window handling is not an equivalence rule because headers differ. Instead
`lgwin_candidates` tries the cheapest-header window that is large enough (16 for inputs up to
65,520 bytes, otherwise `max(18, w_min)`), the stock 22, and a band below the needed size
(4 windows for the quick grid, everything from 10 for the full grid).

## Search design and measured effect

`ref-best` stages (see `src/krapfli_bench/search.py`): quality sweep 0..11; one-at-a-time
variation of lgwin, lgblock, font mode, size hint class, literal context modeling and
distance parameters around the stock configuration; combination of the per-parameter winners
(and the combination at every quality); then hill climbing (quick grid: block size, window,
mode, LCM, plus a complete NDIRECT/NPOSTFIX refinement; full grid: every parameter, up to 4
rounds). Candidates run in parallel; each candidate's size and output hash is cached per file;
duplicates of equivalent configurations are not run and identical outputs are counted. The
winner is the smallest output that round-trips through the unmodified reference decoder.

Effort on the baseline runs: the quick grid ran 69.7 configurations per dev file and 72.8 per
held-out file on average (35 to 98), about 15,500 CPU seconds per split, 425 and 384
candidate outputs were duplicates of an earlier candidate despite the equivalence rules.

Where the savings come from, measured from the cached quick-grid candidates plus the full-grid
candidates on files up to 2 MB (`krapfli-bench params-study --attribution`). Each cell is bytes
saved against stock `-q 11 -w 22` when only that parameter group is changed per file, then
the best candidate over all parameters:

| split | files | stock bytes | quality | lgwin | lgblock | mode | size_hint | LCM | distance | all |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| dev | 105 | 44,765,713 | 33 (0.000%, 3 files) | 419,036 (0.936%, 28 files) | 40,551 (0.091%, 42 files) | 36,023 (0.080%, 44 files) | 0 | 56 (0.000%, 5 files) | 124,726 (0.279%, 91 files) | 574,892 (1.284%, 96 files) |
| heldout | 72 | 35,722,764 | 9 (0.000%, 1 files) | 570,789 (1.598%, 27 files) | 102,224 (0.286%, 25 files) | 13,291 (0.037%, 20 files) | 0 | 21 (0.000%, 3 files) | 35,471 (0.099%, 62 files) | 679,063 (1.901%, 66 files) |

Reading it: most of the aggregate gain is window size (files over 4 MB want a 24-bit window,
which `ref-q11-w24` already captures; the rest is smaller-than-needed windows and
lgblock). Distance parameters help almost every file but each by little (0.1% to 0.3% in
aggregate). Quality, size hints and literal context modeling barely move the aggregate. The
quality sweep matters for edge cases: on the dev split q0 won 6 files and q3 won 3
(already-compressed, random, repetitive and tiny inputs), and q10 won 2; 94 of 105 dev files
and 63 of 72 held-out files are won by q11.

Quick versus full grid (`results/search-full-vs-quick-le2MB.json`, 150 files up to 2 MB from
both splits): stock 10,036,359 bytes, `ref-best` 9,886,912 (+1.489%), `ref-best-full`
9,883,002 (+1.528%). The full grid spends about 2.3 times the search CPU (7,069 s versus
3,031 s for these files) to find 0.04 percentage points more, so the quick grid captures
about 97% of what this search space offers. The full grid was not run on files over 2 MB.

## Reproducing

```sh
cd bench
uv run krapfli-bench params-study                       # about 6 minutes on 9 jobs
uv run krapfli-bench params-study --check-canonical 120 --files calgary/paper1 ...
uv run krapfli-bench params-study --attribution         # needs cached search candidates
```

Manual probes quoted above (large window, stream offset, one-shot API) are plain `refenc`
invocations, for example `refenc -q 11 --lgwin 22 --large-window FILE OUT` and
`refenc -q 11 --lgwin 22 --stream-offset 100 FILE OUT`, followed by `brotli -d`.

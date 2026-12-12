# krapfli-bench

Reproducible benchmark framework for the krapfli Brotli encoder research project
(Phase 3 of `PROJECT_REQUIREMENTS.md`) and the parameter-search baseline (Phase 4).
Python orchestration with uv; the compressors under test are external programs. The pinned C
reference encoder and decoder (google/brotli v1.2.1, commit `db24a98a`) are built only as
benchmark tooling.

## Setup

```sh
scripts/fetch_upstream.sh                      # clone pinned upstream, build ref brotli + refenc
scripts/fetch_upstream.sh --with-rust-brotli   # optional: also cargo install the rust-brotli CLI
cd bench
uv sync
uv run krapfli-bench corpus fetch              # downloads corpus/data and verifies checksums
```

`third_party/build/ref/brotli` is the unmodified reference CLI and is the only decoder used
for round-trip checks and decompression timing. `third_party/build/ref/refenc` (source in
`bench/native/refenc.c`) links the upstream encoder library and exposes every public encoder
parameter, which the parameter search needs.

## Commands

```sh
# Compress, decompress with the reference decoder, verify, and record everything.
uv run krapfli-bench run --encoders ref-q11 ref-q11-w24 ref-best --split dev --jobs 8 \
    --out results/my-run.json          # CSV is written next to the JSON

# Markdown report (any number of result files are merged; later files win per file/encoder).
uv run krapfli-bench report results/my-run.json --baseline ref-q11 --out reports/my-run.md

# Corpus management.
uv run krapfli-bench corpus summary | fetch | verify | pin | doc

# Which encoder parameters are honored (writes results/params-study.json and a table).
uv run krapfli-bench params-study
# Verify the search's equivalence rules on random configurations.
uv run krapfli-bench params-study --check-canonical 120 --files calgary/paper1 ...
# Per-parameter savings from cached ref-best candidates.
uv run krapfli-bench params-study --attribution
```

Useful `run` flags: `--split dev|heldout|all`, `--include-large` (enwik8), `--max-size BYTES`,
`--categories`, `--only SUBSTR...`, `--no-cache`, `--max-search-bytes N` (ref-best skips larger
files), `--decode-repeats N`, `--encoder-file PATH`.

## Encoders

| name | what it is |
|---|---|
| `ref-q11` | unmodified Brotli CLI, `-q 11 -w 22`: the library default window (lgwin 22) |
| `ref-q11-cli` | unmodified Brotli CLI, `-q 11` only: the stock command line, which picks the window from the file size |
| `ref-q11-w24` | unmodified Brotli CLI, `-q 11 -w 24` |
| `ref-best` | best-of-many search over legal parameters of the unmodified encoder, quick grid |
| `ref-best-full` | same, full grid (several times slower) |
| `cmd:[NAME=]TEMPLATE` | any command; `{in}` and `{out}` are replaced, e.g. `cmd:mine=target/release/krapfli {in} -o {out}` |
| names in `bench/encoders.toml` | named command templates (rust-brotli variants are predefined) |

`ref-q11` and `ref-q11-cli` are different baselines. The library default window is lgwin 22,
which `ref-q11` forces. The stock CLI without `--lgwin` (`brotli -q 11 FILE`) uses the smallest
window whose backward limit (`2^w - 16`) covers the file, at most 24, and also passes the file
size as a size hint, so it differs from `ref-q11` for every file that is not roughly 1 to 4 MiB
and sometimes for files in that range. The krapfli CLI guarantees never to be larger than
either. Prefer `ref-q11-cli` when asking "what does `brotli -q 11` give".

A command encoder must write a standard Brotli stream to `{out}`. Placeholders `{brotli}`,
`{refenc}`, `{root}` and `{size}` are also available. Commands are not run through a shell.

## What is measured

Per (file, encoder): original and compressed bytes, compression wall time, CPU time
(user+sys of the child, from `wait4`), and peak RSS (`ru_maxrss` from `wait4`). Then the
compressed file is decoded with the reference decoder; the first run is verified byte for
byte (size and SHA-256), and up to 5 runs (while cumulative decode time stays under 1 s) give
the best-of-N wall time for decompression MB/s and the peak RSS. A failed round trip marks the
record as failed and it is never cached.

Timing caveat: `--jobs N` runs N measurements concurrently, so wall times include some
contention (CPU time and RSS are much less affected). Use `--jobs 1` for publication-grade
timings. Cached records keep the timings of the run that produced them.

## Caching

Results are cached in `bench/.cache/` keyed by (file SHA-256, encoder name, encoder version
hash). The version hash covers the command template and the SHA-256 of the executable (and,
for `ref-best`, the grid and search algorithm version and the `refenc` binary). Re-running with
an unchanged encoder is nearly free. `ref-best` additionally caches every candidate
configuration per file, so growing the grid only evaluates new configurations. Use
`--no-cache` to force fresh measurements (it also bypasses the result cache but not the
candidate cache; delete `bench/.cache/candidates` to reset that).

## Parameter search (`ref-best`)

See `PARAMS.md` for what was measured and why the search is shaped the way it is.
Stages: quality sweep 0..11 and one-at-a-time variation of every honored parameter around the
stock configuration; combination of per-parameter winners; hill climbing (quick grid: block
size, window and distance parameters; full grid: every parameter, up to 4 rounds). Configs
that are provably equivalent (see `canonical()` in `search.py`) are never run twice, identical
outputs are counted as duplicates, and the smallest candidate that round-trips through the
reference decoder wins. Search effort is reported per file (`extra.search`) in the results.

## Layout

- `src/krapfli_bench/`: library and CLI (`cli.py` entry point).
- `native/refenc.c`: parameter-exposing encoder tool.
- `tests/`: pytest tests for the pure logic (`uv run pytest`).
- `results/`: committed result files; `reports/`: generated Markdown reports.
- `.cache/`: git-ignored caches.

Quality gates: `uv run ruff check . && uv run ruff format --check . && uv run mypy && uv run pyright && uv run pytest`.

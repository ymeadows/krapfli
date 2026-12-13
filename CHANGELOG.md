# Changelog

Notable changes to krapfli are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it reaches 1.0. Before 1.0, a
minor version may change behavior or options.

Security fixes are listed under a "Security" heading in plain language.

## Unreleased

### Added

- The `krapfli` command: an ultra-high-effort Brotli encoder that emits standard RFC 7932
  streams, with effort presets 1, 5, 10, 100, and 1000.
- `--recompress`, which shrinks an existing Brotli stream without the original file.
- Guarantees checked on every run: the output decodes to the input and is never larger than
  stock `brotli -q 11`.
- Resource controls: `--threads`, `--time-limit`, and `--memory-limit`.
- `--stats-json` for machine-readable statistics.
- npm packages for build tools under `integrations/` (Node API, Vite plugin, webpack plugin),
  with guides in `docs/integrations/`.
- Several inputs per run, and `-r`/`--recursive` for directories (symbolic links are never
  followed; `.br` files and krapfli's temporary files are skipped), with `-j`/`--jobs` files in
  parallel. A failed file no longer stops the others; the exit status is 1 if any failed.
- `--if-smaller`, `--min-size`, and `-n`/`--dry-run`.
- `--skip-existing`: an input whose output file already exists is skipped before compression
  and reported with `skip_reason` `output_exists` (exit status 0 if nothing failed). Only
  existence is checked, as with `rsync --ignore-existing`; modification times are not
  compared. It cannot be combined with `--force` or `-c`.
- `--json`: newline-delimited JSON records on standard output (one per file, then a summary),
  with stable error codes. Usage errors and interrupts are also reported as JSON records. The
  schema is in `docs/krapfli-json.schema.json`.
- `--version --json`, with an `encoder_fingerprint` for cache keys.
- One concise line per file on standard error, a summary line for batches, `-q`/`--quiet`, a
  progress line on terminals, and color with `--color auto|always|never` (`NO_COLOR` is honored).
- Environment defaults: `KRAPFLI_EFFORT`, `KRAPFLI_THREADS`, `KRAPFLI_JOBS`, and
  `KRAPFLI_MEMORY_LIMIT`.
- SIGINT and SIGTERM handling: temporary files are removed, one line is printed, and the exit
  status is 130 or 143. A second Ctrl-C exits at once.
- `--completions bash|zsh|fish`, a man page (`docs/krapfli.1`), and `docs/CLI.md`, all generated
  from the same option table as `--help`.
- Combined short flags (`-fq`), attached short values (`-j4`), `-h`/`--help` anywhere on the
  line, and "did you mean" suggestions for mistyped options.

### Changed

- Inputs up to 16 KiB get a faster dictionary index and a longer prefix code search. They
  are about 0.17% smaller for about the same CPU, and the encoder fingerprint is now `out2`.

- `--help` leads with examples, groups options, and fits in 60 lines. Running `krapfli` with no
  arguments prints a short usage with examples (still exit status 2).
- Error messages say what to do next, for example
  `output 'app.js.br' already exists; pass --force to replace it`, and no longer include
  `(os error N)`.
- A directory given without `-r` is reported as such, with a hint to pass `-r`.
- Compressed output is unchanged.

### Security

- `--memory-limit` now holds on highly repetitive input. Before, 16 MiB of zeros with
  `--memory-limit 1G` peaked at 7.8 GB: for every 64 KiB parse segment the parser allocated
  literal cost sums reaching back to the start of a long run, and the system allocator kept
  the freed blocks. The sums now cover only the segment (the output is unchanged), and the
  limit now covers the data, the seed encoders, and every optimizer stage, not only the parse
  graph and match tables. Structures that do not fit are reduced or skipped, and an input
  whose stock seed does not fit is refused. Without a limit, these inputs also use far less
  memory (1.7 GB down to 0.26 GB for 4 MiB of zeros).
- The optimizer's memory budget no longer depends on `--threads`, so neither does the output
  under `--memory-limit`.

# Changelog

Notable changes to krapfli are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it reaches 1.0. Before 1.0, a
minor version may change behavior or options.

Security fixes are listed under a "Security" heading in plain language.

## Unreleased

### Added

- `vite-plugin-krapfli` warns when it compresses HTML while Vite's `html.cspNonce` is set. A server
  cannot fill in the nonce inside a `.br` file.

### Security

- The `krapfli` npm package and the Vite and webpack plugins no longer compress source maps by
  default. A `.map.br` file slips past deploy steps and server rules that match only `*.map`, which
  could publish your source code. If you serve source maps on purpose, add `map` to `include`. If you
  built with an earlier version, check your deployment for `.map.br` files.

## 0.2.0 (December 22, 2026)

The compressed output is the same as in 0.1.1.

### Added

- `krapfli-ffi`, a C interface for compressing and decompressing in memory
  (`crates/krapfli-ffi/include/krapfli.h`). Build it from source with
  `cargo build --release -p krapfli-ffi`.
- The compression pipeline is a library crate of its own, `krapfli-encoder`.

## 0.1.1 (December 22, 2026)

The compressed output is the same as in 0.1.0.

### Added

- Packages for Homebrew, npm, PyPI, crates.io, Debian, RPM, and Alpine, and a container image.
  See "Install" in the README.
- The `krapfli` npm package brings the binary for Linux and macOS (x64 and arm64) as an optional
  dependency, and has a `krapfli` command that runs it. The Node API prefers that binary to one on
  `PATH`; the `binary` option and `KRAPFLI_BIN` still come first.
- A prebuilt binary for macOS on Intel.

### Changed

- The prebuilt Linux binaries are static (musl), so they run on any distribution, and are about
  2 MB instead of 13 MB. Their target names end in `-linux-musl` instead of `-linux-gnu`.
- One `SHA256SUMS` file replaces the `.sha256` file for each archive.

### Security

- Every release file has signed SLSA Build Level 3 provenance, which
  `gh attestation verify` checks.

## 0.1.0 (December 22, 2026)

The first release.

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

- `krapfli-seed` is held to the full workspace lint table, with no relaxed lints and no
  separate file-length limit (every file is at most 600 lines). Integer arithmetic is
  saturating unless the C code means modular arithmetic, indexing is total, long functions
  were split, and all `debug_assert!` were removed. Where the old code would have panicked,
  the encoder now does the nearest harmless thing, so a defect would produce a wrong stream
  instead of a panic; krapfli decodes every candidate and compares it with the input, so a
  wrong stream is rejected. Output is unchanged (byte-identical to the C encoder on 1,840
  corpus encodings). Seed encoding is about 2% slower on English text at quality 11 and
  unchanged on other inputs measured; peak memory is unchanged.
- The seed streams now come from `krapfli-seed`, a safe Rust port of the Google C encoder at
  qualities 10 and 11 (adopted from mbrotli), instead of the C encoder itself. Its output is
  byte-identical to the C encoder v1.2.1, so compressed output is unchanged; the release
  binary no longer contains C code, and compression takes about 7 to 13% less CPU (measured
  at efforts 5 and 1). `--version --json` reports `reference_encoder` as
  `krapfli-seed 0.1.0 (google/brotli 1.2.1)`, and the encoder fingerprint ends in `.rs`
  instead of `.cref`. The C encoder remains available with the `cref` Cargo feature and is
  used by the tests as the oracle. The seed encoder's peak memory is higher than the C
  encoder's on some inputs (about 30% more on a 4 MiB text file).

- Inputs up to 16 KiB get a faster dictionary index and a longer prefix code search. They
  are about 0.17% smaller for about the same CPU, and the encoder fingerprint is now `out2`.

- `--help` leads with examples, groups options, and fits in 60 lines. Running `krapfli` with no
  arguments prints a short usage with examples (still exit status 2).
- Error messages say what to do next, for example
  `output 'app.js.br' already exists; pass --force to replace it`, and no longer include
  `(os error N)`.
- A directory given without `-r` is reported as such, with a hint to pass `-r`.
- `--effort` and `KRAPFLI_EFFORT` accept 1 to 1000; a higher value is a usage error. Every
  effort tier already topped out at 1000, and levels above it ran fewer optimizer passes than
  1000 itself, so they were never a stronger setting. Output for levels 1 to 1000 is unchanged.
- Compressed output is unchanged.

### Security

- The default build no longer links C code: the vendored C encoder, which processes untrusted
  input, is replaced by `krapfli-seed` (safe Rust, `#![forbid(unsafe_code)]`, overflow checks
  on in release). A defect in the seed encoder is not memory corruption. See
  `docs/development/SEED_ENCODER_AUDIT.md`.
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
- `-r` no longer follows a file or directory that is swapped for a symbolic link while a batch
  runs. Before, a local user who could write to the tree could, during the seconds a batch ran,
  make krapfli read a file outside the tree into a `.br` file inside it, or create (and with
  `-f`, replace) `.br` files in another directory. Now each directory is opened relative to its
  parent and each file relative to its directory, both must still be the ones the walk found,
  and the `.br` file is created in that same directory. A file whose path changed during the
  run fails with the new error code `input_changed`. Outputs named on the command line have
  their directory resolved once, before compression starts.
- Outputs no longer get default permissions. A `.br` file of a private (0600) input used to be
  created readable by everyone (0644 with the usual umask), and the temporary file was
  world-readable while being written. Now the temporary file is owner-only, and the output gets
  the input's permission bits and group, as `brotli` and `gzip` do (group bits are dropped if
  the group cannot be set). Output written from standard input is 0600.
- With `-f`, an output could replace another input of the same run (`krapfli -f a a.br`
  replaced the input `a.br` with the compressed `a`). Every input's identity is now collected
  before any work starts, and an output that is any input is refused with `same_file`.
- `krapfli -c a.txt >> a.txt` appended compressed data to its own input, because only standard
  input's identity was checked. Standard output redirected to any input file is now refused
  before any work starts, as `cat` does.
- On file systems without hard links, an output created without `--force` could replace a file
  of the same name that appeared during the run, because the fallback checked and then renamed.
  It now uses an atomic rename that refuses to replace (Linux and macOS), and elsewhere fails
  with a message suggesting `--force`.
- Closing the terminal (SIGHUP) left temporary files behind. SIGHUP is now handled like
  SIGTERM: temporary files are removed and the exit status is 129. If the thread that handles
  signals cannot start, the first signal now ends the process at once instead of being
  ignored.
- In `--json` output, a file name that is not valid UTF-8 was shown only in a lossy form, so two
  different files could get identical records. Such records now also carry the exact name bytes
  in base64 (`input_path_b64`, `output_path_b64`). The fields are absent for UTF-8 names, so
  existing consumers see no change.

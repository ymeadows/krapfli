# krapfli command-line reference

`krapfli` compresses files into standard Brotli (RFC 7932) streams. Every output is decoded
and checked against its input before it is written, and it is never larger than stock
`brotli -q 11`. This page is the full reference; `krapfli --help` is the short version and
`man krapfli` (from [`docs/krapfli.1`](krapfli.1)) is the same content as a man page.

- [Quick start](#quick-start)
- [How inputs and outputs work](#how-inputs-and-outputs-work)
- [Options](#options) (generated from the option table)
- [Batches, jobs, and threads](#batches-jobs-and-threads)
- [What is printed where](#what-is-printed-where)
- [JSON output](#json-output)
- [Error codes](#error-codes)
- [Interrupts](#interrupts)
- [Using krapfli from scripts and AI agents](#using-krapfli-from-scripts-and-ai-agents)
- [Stability](#stability)
- [Shell completions and the man page](#shell-completions-and-the-man-page)

## Quick start

```sh
krapfli app.js                        # writes app.js.br (effort 5)
krapfli app.js style.css index.html   # several files, in parallel
krapfli -r --if-smaller dist          # every file under dist, skipping ones that do not shrink
krapfli --effort 100 -o out.br in     # work harder, choose the output name
krapfli -c - < data.json > data.json.br
krapfli --recompress -o new.br old.br # shrink an existing Brotli stream
krapfli -n -r dist                    # dry run: list what would be compressed
krapfli --json --quiet -r dist        # one JSON object per file on standard output
```

Running `krapfli` with no arguments prints a short usage with examples to standard error and
exits with status 2 (a usage error), so a script that forgets its arguments fails loudly.

## How inputs and outputs work

- Each `INPUT` is compressed to `INPUT.br` next to it. An existing output is never replaced
  without `--force`, and no input of the run is ever replaced, even with `--force` (including
  through hard links, symbolic links, or a different spelling of the same path). For example,
  `krapfli -f a a.br` compresses `a.br` to `a.br.br` but refuses to write `a.br` for `a`,
  because `a.br` is an input too (`same_file`).
- `-o FILE` and `-c` (standard output) need exactly one input.
- `INPUT` `-` reads standard input and, unless `-o` is given, writes standard output. It must be
  the only input. krapfli refuses to write compressed data to a terminal.
- If standard output is redirected to a file that is one of the inputs (`krapfli -c a >> a`, or
  `krapfli --json a b >> a`), krapfli refuses the run before doing any work, as `cat` does,
  with `same_file` and exit status 1. Nothing is written to standard output in that case, not
  even a JSON `error` record, since it would change the input.
- A directory needs `-r`. With `-r`, krapfli visits the files under each directory in sorted
  path order. It never follows symbolic links (to files or directories), and it skips files
  whose names end in `.br` and its own temporary files (`.krapfli-*.tmp`). Hidden files are
  compressed like any other file.
- Files found by `-r` stay safe while the tree changes under a running batch. Each directory
  is opened relative to its parent, and each file relative to its directory, without following
  symbolic links, and both must still be the ones the walk found (same device and inode) when
  the file's turn comes. The `.br` file is created and moved into place in that same open
  directory. A file or directory that was replaced, moved, or swapped for a symbolic link in
  the meantime fails with `input_changed`; it is never followed. The directory named on the
  command line, and files named on the command line, are opened by their path, so a symbolic
  link given there is followed. On platforms other than Unix krapfli falls back to path-based
  checks, which do not detect such a swap during the run.
- `--skip-existing` skips an input whose output file already exists, reporting it as
  `skipped` with `skip_reason` `output_exists` (exit status 0 if nothing failed). The rule is
  existence only, as with `rsync --ignore-existing` and `cp -n`: modification times are not
  compared, so an output older than a changed input is kept as it is. File inputs are skipped
  before their contents are read; standard input with `-o` is read but never compressed. The
  usual safety checks still apply, so an output path that is the input itself, a symbolic
  link, or not a regular file is still an error. `--skip-existing` cannot be combined with
  `--force` or with output to standard output (usage errors).
- `--min-size SIZE` skips smaller inputs without reading them. `--if-smaller` compresses, then
  skips writing when the `.br` would not be smaller than the input; nothing is written or
  removed in that case. Skipped files count as success.
- Outputs are written to a temporary file in the destination directory, synced, and then
  renamed or linked into place, so a crash or interrupt never leaves a partial output.
  Without `--force` the temporary file is hard-linked to the output name, which fails if a file
  of that name appeared in the meantime. On a file system without hard links krapfli uses an
  atomic rename that also refuses to replace a file (Linux `renameat2` with
  `RENAME_NOREPLACE`, macOS `renameatx_np` with `RENAME_EXCL`); where neither is available it
  fails with `io_error` and suggests `--force`, which replaces atomically.
- The temporary file is readable and writable by its owner only while it is written. The
  output then gets the input's permission bits (`mode & 0777`, without setuid, setgid, or
  sticky bits) and the input's group, as `brotli` and `gzip` do; if the group cannot be set,
  the group permission bits are dropped. An output written from standard input gets mode
  0600, as with `brotli`. `--stats-json FILE` gets the same permissions as the output. On
  platforms other than Unix the platform defaults apply.
- `-n` / `--dry-run` checks every input and output as a real run would (missing files, existing
  outputs without `--force`, unsafe paths) and reports what would happen, including inputs
  `--skip-existing` would skip, but reads no file contents and writes nothing.
- Size limits: by default krapfli refuses an input file, or standard input, larger than 1 GiB
  (`input_too_large`). With `--recompress` it also refuses a Brotli stream that would decode to
  more than 1 GiB (`invalid_stream`). `--memory-limit SIZE` can lower these caps (the input cap
  becomes SIZE, the decoded-size cap becomes SIZE divided by 64) but never raises them above
  1 GiB. Without `--memory-limit` there is no overall memory cap, and the working set is many
  times the input size.

## Options

Options and inputs can come in any order. Long options take their value as `--effort 10` or
`--effort=10`; short ones as `-j 4` or `-j4`. Short flags combine (`-fq`). `--` ends the
options, so `krapfli -- -file-starting-with-dash` works. `-h` or `--help` anywhere on the line
prints help and does nothing else. A mistyped option gets a suggestion
(`unknown option '--efort'; did you mean '--effort'?`).

Environment variables supply defaults for a few options. A flag always wins, an empty variable
counts as unset, and an invalid value is a usage error that names the variable. There is no
configuration file.

<!-- BEGIN GENERATED OPTIONS (krapfli docgen; do not edit) -->

### Input and output

| Option | Description |
| --- | --- |
| `-o, --output FILE` | Write to FILE instead of INPUT.br (one input). Never replaces an existing file without --force, and never the input itself. |
| `-c, --stdout` | Write to standard output (one input). Refused when standard output is a terminal. |
| `-f, --force` | Replace existing output files (never an input). |
| `-r, --recursive` | Compress every file under each DIR argument. Symbolic links are never followed, and files ending in .br and krapfli's own temporary files are skipped. Files are visited in sorted order. |
| `-j, --jobs N` | Files compressed at once (default: see below). Defaults to the number of cores, at most the number of files. Jobs share the cores: each job gets cores/N threads unless --threads is given. Default from KRAPFLI_JOBS. |
| `-n, --dry-run` | Show what would be done; write nothing. Checks inputs and outputs as a real run would, but compresses nothing. |
| `--if-smaller` | Skip a file whose .br would not be smaller. The file is reported as skipped, and nothing is written or removed. |
| `--skip-existing` | Skip inputs whose output file already exists. Like rsync --ignore-existing: an existing output file is kept even when it is older than its input, and the input is reported as skipped before any compression. Not with --force or standard output. |
| `--min-size SIZE` | Skip inputs smaller than SIZE, e.g. 1K. |

### Compression

| Option | Description |
| --- | --- |
| `--effort N` | Effort: 1, 5 (default), 10, 100, or 1000. Any level from 1 to 1000 is accepted. Levels 2 to 5, 6 to 10, and 11 to 99 each do the same work; a higher preset is never larger than a lower one. Default from KRAPFLI_EFFORT. |
| `--iterations N` | Passes of the top effort tier. |
| `--threads N` | Threads per file (default: cores/jobs, max 8). Output never depends on the thread count. Default from KRAPFLI_THREADS. |
| `--time-limit SECS` | Start no new work after SECS; keep the best. Checked between seeds, tiers, meta-blocks, rounds, and restarts. The output then depends on timing. |
| `--memory-limit SIZE` | Memory budget per run, e.g. 512M or 2G. Covers the data, the seed encoders, and every optimizer run; an input whose stock seed does not fit is refused, and optimization degrades to fit. The output may then differ from an unlimited run, but not with --threads. With --jobs the budget is split between jobs. Default from KRAPFLI_MEMORY_LIMIT. |
| `--seed N` | Seed for randomized decisions (default 0). |
| `--lgwin N` | Largest window size exponent, 10 to 24. |
| `--recompress` | Treat inputs as Brotli streams to shrink. |

### Output and reporting

| Option | Description |
| --- | --- |
| `-q, --quiet` | Print errors only. |
| `-v, --verbose` | Print per-candidate statistics. |
| `--json` | Print one JSON object per file on stdout. Newline-delimited JSON; see the schema in docs/CLI.md. Not with --stdout. |
| `--stats-json PATH` | Write detailed statistics (one input). PATH '-' means standard output. |
| `--color WHEN` | Color on stderr: auto, always, or never. auto (the default) uses color only on a terminal, when NO_COLOR is unset and TERM is not dumb. |
| `--no-color` | Same as --color never. |

### Information

| Option | Description |
| --- | --- |
| `-h, --help` | Print this help. |
| `-V, --version` | Print the version (with --json: as JSON). |
| `--completions SHELL` | Print a bash, zsh, or fish completion script. |

### Environment variables

| Variable | Meaning |
| --- | --- |
| `KRAPFLI_EFFORT` | Default for --effort. |
| `KRAPFLI_THREADS` | Default for --threads. |
| `KRAPFLI_JOBS` | Default for --jobs. |
| `KRAPFLI_MEMORY_LIMIT` | Default for --memory-limit. |
| `NO_COLOR` | When set and not empty, --color auto does not use color. |
| `TERM` | When dumb, --color auto does not use color and no progress line is drawn. |

### Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success: every file was written, skipped on purpose, or (with --dry-run) checked. |
| 1 | A runtime error: at least one file failed. The other files were still processed. |
| 2 | A usage error: unknown option, bad value, or conflicting options. Nothing was done. |
| 129 | Hung up by SIGHUP (the terminal was closed). Temporary files were removed. |
| 130 | Interrupted by SIGINT (Ctrl-C). Temporary files were removed. |
| 143 | Terminated by SIGTERM. Temporary files were removed. |
<!-- END GENERATED OPTIONS -->

## Batches, jobs, and threads

Several inputs, or `-r`, make a batch. `--jobs N` files are compressed at once and each uses
`--threads T` threads. By default krapfli fits the product to the number of cores:

| Given | Jobs | Threads per file |
| --- | --- | --- |
| nothing | cores, at most the number of files | cores / jobs, 1 to 8 |
| `--jobs N` | N (at most the number of files) | cores / N, 1 to 8 |
| `--threads T` | cores / T | T |
| both | as given | as given |

A single file therefore runs exactly as before batches existed: one job using up to 8 threads.
`--memory-limit` is split evenly between jobs. The compressed bytes never depend on `--threads`.
They do not depend on `--jobs` either, except under a `--memory-limit` so tight that a job's
share changes how much optimization fits (see [Memory limit](#memory-limit)). A failed file
does not stop the batch; the exit status is 1 if any file failed.

Results are reported in input order whatever the completion order, so output is the same from
run to run.

## Memory limit

`--memory-limit SIZE` (or `KRAPFLI_MEMORY_LIMIT`) bounds the heap memory of each job (with
`--jobs`, each job gets an equal share). krapfli charges every structure whose size depends on
the input before allocating it, with estimates measured on worst-case inputs:

1. What the job holds throughout: 32 MiB plus 12 bytes per input byte (the data, the seed
   streams, the candidates, and the verification decode), plus the stream being recompressed.
2. One slot per worker thread: the larger of the reference encoder's working set (16 bytes per
   input byte) and one optimizer run's budget. The optimizer gets what it needs to work as
   without a limit, or what remains after step 1 if that is less. Threads are lowered until the
   slots fit.
3. Inside an optimizer run, each meta-block is charged its parse and entropy working set (by
   effort level), its match source (a kept match table, built with a cap on its matches, or the
   sliding match finder), and its parse graph. What does not fit is reduced or skipped: fewer
   labels per position, no kept match table, fewer entropy threads, a higher tier or the
   meta-block structure stage left out, or the meta-block kept as it is. A run never aborts for
   lack of budget; it keeps the best verified candidate.

An input whose held bytes plus one encoder slot exceed the limit is refused before any work
with error code `memory_limit` (exit status 1), since not even the stock `brotli -q 11` seed
could be produced.

Under a limit the output may be larger than without one, but it is deterministic: every
decision depends only on the limit (per job), the input, and the options, never on `--threads`
or timing.

The estimates do not cover allocator overhead or freed memory that the system allocator keeps
mapped. On macOS 26 (Apple Silicon) the measured peak memory footprint stayed below the limit
on every input we tried, for example 94 MB for 4 MiB of zeros at `--memory-limit 256M` and
238 MB for 3 MiB of zeros followed by 1 MiB of random bytes at the same limit, of which the
Rust heap was 80 MB and the rest the reference encoder and freed blocks the allocator kept.
Treat about 10% of the limit as the slack to allow for. Without `--memory-limit` there is no
overall cap.

## What is printed where

Standard output carries only primary output: compressed data (with `-c` or `-`), `--json`
records, `--stats-json -`, `--help`, `--version`, and `--completions`. Everything else goes to
standard error:

- By default, one line per file, for example
  `app.js -> app.js.br  184,220 -> 41,873 bytes (77.3% smaller; 1.9% smaller than brotli -q 11)`,
  and for a batch a summary line such as
  `krapfli: 12 files: 11 written, 1 skipped, 0 failed; 1,234,567 -> 345,678 bytes (72.0% smaller) in 3.2 s`.
- Errors as `krapfli: error: WHAT; WHAT TO DO`, prefixed with the input name in a batch. Usage
  errors add `Try 'krapfli --help' for usage.`
- `-q` / `--quiet` prints errors only. `-v` / `--verbose` adds per-candidate statistics.
- When standard error is a terminal (and `TERM` is not `dumb`, and `--quiet` is off), a progress
  line shows the current file, its stage (reading, building baselines, screening, optimizing,
  writing), and the elapsed time. It appears within 100 ms and is erased before other output. It
  never appears in pipes, log files, or CI.
- Color is used only on standard error, and with `--color auto` (the default) only when it is a
  terminal, `NO_COLOR` is unset or empty, and `TERM` is not `dumb`. `--color always` overrides
  `NO_COLOR`; `--no-color` is the same as `--color never`.

## JSON output

`--json` writes newline-delimited JSON (one object per line) to standard output: one `file`
record per input in input order, then one `summary` record. A failure that ends the whole run
(a usage error, or an interrupt) is reported as a final `error` record instead, also on standard
output, and the human message still goes to standard error. `--json` cannot be combined with
`-c` or with standard input written to standard output, since standard output would then carry
compressed data too. The machine-readable schema is
[`docs/krapfli-json.schema.json`](krapfli-json.schema.json) (JSON Schema 2020-12); a test checks
real output against it.

Every record has `"schema": 1` and a `type`. Paths are given as passed on the command line (or
as found by `-r`); bytes that are not valid UTF-8 become U+FFFD. Because two different names can
then look the same, a `file` record for such a name also carries the exact bytes in base64 (see
`input_path_b64` and `output_path_b64` below). Those two fields are absent for names that are
valid UTF-8, so a consumer must not require them. Only Unix names are plain bytes; on other
platforms the fields never appear.

`file` record:

| Field | Type | Meaning |
| --- | --- | --- |
| `input` | string | Input path; `-` for standard input. |
| `output` | string | Output path; `-` for standard output. Present even if nothing was written. |
| `input_path_b64` | string, optional | Only when the input name is not valid UTF-8: its exact bytes in standard base64 (RFC 4648, padded). |
| `output_path_b64` | string, optional | Only when the output name is not valid UTF-8: its exact bytes in standard base64. |
| `status` | string | `written`, `skipped`, `failed`, or `planned` (dry run). |
| `skip_reason` | string or null | `not_smaller` (`--if-smaller`), `below_min_size` (`--min-size`), or `output_exists` (`--skip-existing`). |
| `input_bytes` | integer or null | Input size. |
| `output_bytes` | integer or null | Size of the best verified stream (also for `not_smaller`). |
| `baseline_bytes` | integer or null | Stock `brotli -q 11` size, or the input stream with `--recompress`. |
| `saved_bytes` | integer or null | `input_bytes - output_bytes`; negative if the output is larger. |
| `percent_saved` | number or null | Saved bytes as a percent of the input, two decimals. |
| `percent_saved_vs_baseline` | number or null | Saved bytes as a percent of the baseline. |
| `effort` | integer | Effort level used. |
| `elapsed_ms` | integer | Wall-clock time for this file. CPU time is not reported. |
| `time_limit_reached` | boolean | `--time-limit` stopped some work. |
| `error` | object or null | `{"code": ..., "message": ...}` when `status` is `failed`. |

`summary` record: `files`, `written`, `skipped`, `failed`, `planned`, `input_bytes` and
`output_bytes` (sums over written files), `elapsed_ms`, and `exit_code`.

`error` record: `error` (`{"code", "message"}`) and `exit_code`.

`krapfli --version --json` prints one `version` record: `tool`, `version`, `reference_encoder`
(`krapfli-seed 0.1.0 (google/brotli 1.2.1)` in the default build, whose safe Rust seed encoder
gives the same bytes as that C version; `google/brotli 1.2.1` in a build with the `cref` feature,
which uses the C encoder itself; null in a build without reference seeds), and
`encoder_fingerprint` (ending in `.rs`, `.cref`, or `.pure` for those three builds). The fingerprint changes whenever the compressed bytes for some input and
options may change, so it is the right thing to put in a cache key (with the input hash and the
options). See CONTRIBUTING.md for the rule that keeps it honest.

Example:

```sh
$ krapfli --json --quiet --effort 1 app.js missing.js
{"schema":1,"type":"file","input":"app.js","output":"app.js.br","status":"written","skip_reason":null,"input_bytes":152089,"output_bytes":45781,"baseline_bytes":46487,"saved_bytes":106308,"percent_saved":69.89,"percent_saved_vs_baseline":1.51,"effort":1,"elapsed_ms":2366,"time_limit_reached":false,"error":null}
{"schema":1,"type":"file","input":"missing.js","output":"missing.js.br","status":"failed","skip_reason":null,"input_bytes":null,"output_bytes":null,"baseline_bytes":null,"saved_bytes":null,"percent_saved":null,"percent_saved_vs_baseline":null,"effort":1,"elapsed_ms":0,"time_limit_reached":false,"error":{"code":"not_found","message":"cannot open input 'missing.js': no such file or directory; check the path"}}
{"schema":1,"type":"summary","files":2,"written":1,"skipped":0,"failed":1,"planned":0,"input_bytes":152089,"output_bytes":45781,"elapsed_ms":2367,"exit_code":1}
```

`--stats-json PATH` is separate and unchanged: one detailed document about a single run
(candidates, seeds, guarantees), for one input only.

## Error codes

`error.code` values are stable; the messages are for people and may change.

| Code | Kind | Meaning |
| --- | --- | --- |
| `unknown_option` | usage | No such option; the message suggests the nearest one. |
| `missing_value` | usage | An option needs a value. |
| `invalid_value` | usage | An option value is out of range or malformed. |
| `invalid_env` | usage | A `KRAPFLI_*` variable has an invalid value. |
| `unexpected_value` | usage | A flag was given a value (`--force=yes`). |
| `missing_input` | usage | No input was given. |
| `conflicting_options` | usage | Options that cannot be combined (for example `-o` with several inputs). |
| `terminal_output` | usage | Compressed data would go to a terminal. |
| `not_found` | file | The input (or a directory) does not exist. |
| `permission_denied` | file | The file system refused access. |
| `io_error` | file | Another I/O failure. |
| `not_regular_file` | file | The input is a device, socket, or similar. |
| `is_directory` | file | A directory was given without `-r`. |
| `same_file` | file | The output would replace the input or another input of the run, or standard output is an input file. |
| `output_exists` | file | The output exists; pass `--force` to replace it, or `--skip-existing` to keep it. |
| `output_unsafe` | file | The output is a symbolic link or not a regular file. |
| `input_changed` | file | A file or directory found by `-r` was replaced or moved during the run; the file was not compressed. |
| `input_too_large` | file | The input exceeds the size limit (1 GiB by default, or a smaller `--memory-limit`). |
| `memory_limit` | file | The estimated working set exceeds `--memory-limit`. |
| `invalid_stream` | file | `--recompress` input is not a valid, acceptable Brotli stream. |
| `out_of_memory` | file | Memory ran out while reading the input. |
| `interrupted` | run | SIGINT, SIGTERM, or SIGHUP arrived. |
| `internal` | file | A bug; please report it. |

## Interrupts

On SIGINT (Ctrl-C), SIGTERM, or SIGHUP (the terminal was closed), krapfli stops within a
fraction of a second, removes the temporary files of outputs still being written, prints one
line to standard error (plus an `error` record with `--json`), and exits with 130 (SIGINT), 143
(SIGTERM), or 129 (SIGHUP). Outputs that were already complete stay; no partial output is ever
left. A second signal exits immediately without cleanup, and so does the first one in the rare
case that krapfli could not start the thread that handles signals. SIGQUIT keeps its default
action (exit with a core dump), so, like SIGKILL, it can leave a `.krapfli-*.tmp` file behind.

## Using krapfli from scripts and AI agents

Recommended invocation:

```sh
krapfli --json --quiet [--effort N] [--if-smaller] [--force] FILE... | ...
krapfli --json --quiet -r DIR
```

- Read standard output line by line; each line is a JSON object. Branch on `type`, `status`,
  and `error.code`, never on message text. The last line is a `summary` (or an `error` record
  for a usage error or interrupt), and its `exit_code` matches the process exit status.
- With `--quiet`, standard error holds only error lines, which repeat the `error.message` of
  failed records for a human reader.
- krapfli never prompts, so it is safe to run without a terminal. It never overwrites without
  `--force`; re-running a batch without `--force` reports `output_exists` failures for files
  already done, which is a safe outcome to check for.
- To resume an interrupted or partly failed batch, add `--skip-existing`: files already done
  are `skipped` with `skip_reason` `output_exists` and the exit status stays 0. It checks only
  that the output exists, not that it is current, so after changing inputs use `--force`
  instead (it recompresses everything).
- Use `--dry-run --json` first to see exactly which files would be touched.
- Use `krapfli --version --json` to discover the version and the `encoder_fingerprint` for
  caching. Use `krapfli --help` for the option list; it is short and stable in shape.
- Output bytes depend only on the input, the options, and `--seed` (not on `--jobs`,
  `--threads`, or timing, unless `--time-limit` is used).

## Stability

Stable, changed only with a deprecation period and a CHANGELOG entry:

- Option names and meanings, exit codes, and environment variable names.
- `--json` records: field names, types, and meanings, and the `status`, `skip_reason`, and
  `error.code` values. New fields and new codes may be added within the same `schema`; a
  removal or change of meaning increments `schema`.
- `--stats-json` fields, and the `--version --json` record.
- The compressed bytes for a given `encoder_fingerprint`, input, and options.

Not stable: the wording and layout of anything printed to standard error (per-file lines,
summary lines, error messages, progress, `--verbose` statistics), the `--help` text, and the
exact message strings inside JSON records. Scripts should not parse them.

## Shell completions and the man page

```sh
krapfli --completions bash > ~/.local/share/bash-completion/completions/krapfli
krapfli --completions zsh  > "${fpath[1]}/_krapfli"
krapfli --completions fish > ~/.config/fish/completions/krapfli.fish
man ./docs/krapfli.1
```

Completions are a flag rather than a `completions` subcommand on purpose: krapfli takes file
names as positional arguments, and a file named `completions` must keep working.

`--help`, the completion scripts, the man page, and the options section above are all
generated from one option table in `crates/krapfli-cli/src/args/spec.rs`. Tests fail if the
committed `docs/krapfli.1` or this page's options section is out of date; regenerate both with
`KRAPFLI_BLESS=1 cargo test -p krapfli-cli docgen`.

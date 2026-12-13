# Final adversarial audit of krapfli's published claims

> **Status.** This audit describes the tree as of December 12, 2026. It is kept as written and is
> not updated. Findings that were fixed afterwards (checked against `git log` and the current code):
>
> - Stdin overwrite guard (section 3b): fixed in `432b8f4`; the CLI now records the identity of
>   standard input and refuses an output that is the same file.
> - Signal handling and temp cleanup (section 3a): SIGINT and SIGTERM now remove temporary files
>   (`crates/krapfli-cli/src/signals.rs`, added in `396b0ea`). SIGKILL or power loss can still leave
>   a `.krapfli-*.tmp` file, and the README says so.
> - Default effort (section 5, item 7): the default is now 5, not 10 (`--help` and
>   `crates/krapfli-cli/src/args/spec.rs`).
> - Held-out wording (section 1d) and the effort 1 window 22 wording (section 2d): the README was
>   corrected in `432b8f4`. The held-out set itself is still not clean; the README says so.
> - No memory cap without `--memory-limit` (section 4d): documented in the README and SECURITY.md;
>   the default 1 GiB input and decoded-output caps are described there too. The default limits
>   themselves were not changed.
> - Mutation testing coverage (section 5, item 9): complete runs now exist for three crates, see
>   `docs/QUALITY_BASELINE.md` section 3. There is still no complete run for `krapfli-opt`.
>
> Script and output paths under `/private/tmp` (now shown as `<scratch>`) were session scratch
> files. They are not in the repository.

Auditor: independent skeptical review, December 12, 2026. Binary under test: `target/release/krapfli`,
which builds clean from the current tree (`cargo build --release -p krapfli-cli` was a no-op) and is
byte-identical to `third_party/build/krapfli-snap5/krapfli` (`cmp` reports no difference). A copy
was taken at the start so concurrent edits could not change it mid-run. Scripts and raw outputs
are in `<scratch>/audit/` (recompute.py, clean.py, run.py, analyze.py,
fsafety.sh, interrupt.py, fuzz.py, cpu.sh, main.tsv, det.tsv, fuzz1.tsv, cpu.txt). At most 6 CPU
cores were used at once. Nothing under `crates/`, `bench/`, or `scripts/` was modified.

Each finding is marked **[ran]** when I verified it by running something, or **[read]** when I
inferred it from reading files.

## Summary of verdicts

| # | Claim | Verdict |
| --- | --- | --- |
| 1a | Benchmark numbers in the README table recompute from the CSVs | Holds, with one rounding error (held-out effort 10 aggregate is 8.50%, not 8.51%) |
| 1b | Baseline is unmodified stock `brotli -q 11` | Holds |
| 1c | Every output was round-trip verified with the reference decoder; no files silently dropped | Holds with caveat (enwik8 excluded from "all files"; the 4 MB cutoff changed between experiments) |
| 1d | "Held-out is 72 files that were never used for tuning" | **Refuted** |
| 1e | Aggregates and medians are presented fairly | Holds with caveat (held-out effort 10 aggregate is 77% one synthetic file; CPU baseline timings are cached from a different run) |
| 2a | Never larger than stock `brotli -q 11` | Holds on everything I ran |
| 2b | No file grows when effort is raised | Holds |
| 2c | Deterministic for a given seed; independent of `--threads` | Holds |
| 2d | README Limitations: effort 1 misses the window 22 default only "on inputs larger than 4 MiB" | **Refuted** (also happens on 64 KiB and 256 KiB inputs; `--help` is accurate) |
| 3a | "An interrupted run never leaves a partial output file" | Holds with caveat for the named output; the README sentence "no partial file is left" is **refuted** (a hidden temp file is left, sometimes empty) |
| 3b | Never overwrites without `--force`, never the input | Holds with caveat (input read from stdin can be overwritten with `--force`) |
| 4a | `forbid(unsafe_code)` in every crate except krapfli-cref | Holds |
| 4b | Strict lints are not escaped in library code | Holds |
| 4c | No panic reachable from untrusted input in the decoder | Holds on 3,000 fuzz cases; no counterexample |
| 4d | "Allocation of attacker-influenced sizes is fallible and bounded by explicit limits" | Holds with caveat (the default bounds let an 809 byte stream use 7.5 GB RSS and 112 s CPU) |
| 4e | Proof receipts contain no `sorry` | Holds, with caveats on what "proven against compiled Rust" covers |
| 5 | Limitations and Status are complete | Holds with caveat (several material omissions, listed in section 5) |

## 1. Benchmark table

### 1a. Recomputed numbers [ran]

Command: `python3 recompute.py` (reads `bench/results/exp4-*.csv` and `exp5-*.csv`, baseline
`ref-q11-cli`; saving per file is `(base - krapfli) / base`; aggregate is over summed bytes; CPU
is the sum of `compress_cpu_s` over files).

| Split | Effort (snapshot) | Files | krapfli bytes | stock bytes | Aggregate | Median | CPU (sum ratio) | README says |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| dev | 1 (4) | 105 | 43,292,657 | 44,372,088 | 2.4327% | 1.544% | 4.8x | 2.43%, 1.54%, 4.8x |
| dev | 5 (4) | 105 | 42,953,168 | 44,372,088 | 3.1978% | 1.985% | 13.0x | 3.20%, 1.99%, 13.0x |
| dev, up to 4 MB | 10 (5) | 94 | 6,389,740 | 6,569,528 | 2.7367% | 2.344% | 46.4x | 2.74%, 2.34%, 46.4x |
| held-out | 1 (4) | 72 | 34,202,443 | 35,188,443 | 2.8021% | 1.421% | 4.3x | 2.80%, 1.42%, 4.3x |
| held-out | 5 (4) | 72 | 33,830,366 | 35,188,443 | 3.8594% | 1.816% | 12.3x | 3.86%, 1.82%, 12.3x |
| held-out, up to 4 MB | 10 (5) | 62 | 4,915,497 | 5,372,398 | **8.5046%** | 1.981% | 42.0x | **8.51%**, 1.98%, 42.0x |

Every number reproduces except the held-out effort 10 aggregate: 456,901 / 5,372,398 = 8.5046%,
which rounds to 8.50%. docs/development/EXPERIMENTS.md prints 8.505% and the README rounded that again to 8.51%.
Trivial in size, but it is a double-rounding error.

Other CPU summaries I computed for context (all from the same CSVs): median per-file CPU ratio is
4.8x, 13.0x, 40.8x (dev) and 4.7x, 13.0x, 42.0x (held-out); the geometric mean is lower at effort
10 (38.6x dev, 38.5x held-out). The README's sum ratio is not the most flattering choice.

Independent CPU check [ran] (`cpu.sh`, 9 files, 3 lanes, stock and krapfli run under the same
load, `/usr/bin/time -p` user plus system): summed ratios came out at or slightly below the
published per-file ratios (for example world192.txt 3.4x at effort 1 and 10.4x at effort 5,
published 3.4x and 9.9x; lodash.js effort 10 37.0x, published 34.9x). The CPU column is not
inflated in krapfli's favor.

### 1b. Baseline is the stock encoder [ran] [read]

- `third_party/build/ref/brotli --version` prints `brotli 1.2.1`. The upstream checkout
  `third_party/brotli-upstream` is at commit `db24a98`, which is exactly `v1.2.1^{commit}`, and
  `git status --porcelain` is empty (no local patches). `scripts/fetch_upstream.sh` pins that
  commit and builds with `-O2 -DNDEBUG`.
- `ref-q11-cli` is `{brotli} -q 11 -f -o {out} {in}` (bench/src/krapfli_bench/encoders.py). No
  window or mode flags.
- On all 81 inputs I ran, the reference binary's `-q 11` output is byte-identical to Homebrew's
  `/opt/homebrew/bin/brotli -q 11` (1.2.1). This rules out a quietly weakened baseline build.

### 1c. Round trip and dropped files [ran] [read]

- All 616 records in the six CSVs have `ok=True` and `roundtrip_ok=True`, with no error text.
- The harness (`bench/src/krapfli_bench/runner.py`, `decoder.py`) decodes every new output with
  `third_party/build/ref/brotli` and compares SHA-256 and size with the manifest. Cached records are
  only stored after that check passes. The JSON headers record the decoder path and its SHA-256.
- Manifest: 106 dev files, 72 held-out. "Dev, all files" is 105 because `lctb/enwik8` (100 MB,
  marked `large`) is excluded. The README calls dev "a 105-file corpus", which is accurate but
  silently excludes the one file that would take longest. Minor.
- Every file up to 4,000,000 bytes was run at effort 10 except held-out `canterbury/ptt5`, which
  appears in the held-out CSVs under the name `calgary/pic` with `split=dev` (see 1d).
- The effort 10 size cutoff changed from 4,194,304 bytes (E-003) to 4,000,000 bytes (E-004 and
  E-005). That dropped held-out `bible.txt` (snapshot 3 effort 10 gain 1.12%, below the median)
  and dev `zeros-4m` (0%). Restoring them lowers the effort 10 medians from 1.981% to 1.935%
  (held-out) and 2.344% to 2.312% (dev). The README's "up to 4 MB" is accurate for the runs shown.

### 1d. "Held-out files were never used for tuning": refuted [read]

1. **Duplicate across splits.** Held-out `canterbury/ptt5` and dev `calgary/pic` have the same
   SHA-256 (`0ec3a750...`) in `corpus/manifest.toml`. The result cache is keyed by content hash,
   so every held-out CSV contains a row named `calgary/pic`, `split=dev`. One of the 72 held-out
   files is a dev file.
2. **Tuning harness defaults to held-out files.** `crates/krapfli-opt/examples/entropy_eval.rs`
   ("Measures the entropy optimizer against the reference encoder") has a default file list that
   includes held-out `canterbury/sum`, `calgary/geo`, `synthetic/json-512k`,
   `synthetic/small-json-1k`, `synthetic/tiny-text-200`, plus the alphabetically first file of
   `web/js` and `web/css`, which are held-out `alpine-3.13.5.min.js` and `animate-4.1.1.min.css`.
3. **Scratch tuning runs on held-out files.** The scratchpad from December 11 holds
   `evalfiles.txt` (86 files) and `run2.txt` through `run12.txt` plus `final.txt`, which are
   successive runs of a prefix code experiment ("old / built / new" sizes and per-component bit
   deltas). 23 of the 86 files are held-out (23 of 72 held-out files, 32%), including
   `bootstrap-icons-gear-fill.svg` (336 bytes in run2, 335 from run6), `leaflet-1.9.4.css`
   (2,955 then 2,951), `pure-3.0.0.min.css`, `cldr-ja-dates.json`, `xhtml1-strict.dtd`,
   `draco-decoder-0.160.0.wasm`. The "web-small" aggregate improved from 280,679 to 280,434 bytes
   across these runs. Commit `e96d202` "Add header-aware prefix code search" lands at 10:47 pm on
   December 11, after `final.txt` (10:38 pm).
4. **A held-out result drove a design change.** docs/development/EXPERIMENTS.md E-001 reports a defect found on
   held-out `synthetic/counter-u32-1m` (effort 10 larger than effort 1) and the fix ("higher
   effort levels must start from, or at least compare against, the lower-effort result").
5. `bench/src/krapfli_bench/cli_study.py` default sample includes held-out `calgary/obj2` (a study
   of reference encoder parameters, so weaker evidence).

Impact [ran] (`clean.py`): excluding the duplicate and the 23 files touched by the tuning runs
moves the held-out medians from 1.421% to 1.397% (effort 1), 1.816% to 1.763% (effort 5), and
1.981% to 1.918% (effort 10). The touched files themselves have higher medians (1.78%, 2.43%,
2.63%) than the untouched ones. The leakage is real but its effect on the headline is about 0.02
to 0.06 points. The claim as written is false; the numbers survive roughly intact.

### 1e. Presentation [ran]

- **Held-out effort 10 aggregate (8.51%) is one synthetic file.** `synthetic/counter-u32-1m`
  goes from 363,274 to 11,488 bytes and supplies 77.0% of all bytes saved. Without it the
  aggregate is 2.10%; without it and the duplicate, 2.07%. The README says the aggregate "is
  dominated by a few highly compressible files"; it is one synthetic file, and the table row
  should say so or exclude it. At effort 1 the same file is 34.8% of savings (aggregate 1.85%
  without it).
- **Dev aggregates are driven by Silesia.** At effort 1, `silesia/mozilla` and `silesia/x-ray`
  supply 58% of the bytes saved. This is legitimate data, but explains why dev aggregates exceed
  dev medians by 0.9 to 1.2 points.
- **CPU baseline timings are stale.** In all exp4 and exp5 files every `ref-q11-cli` record is
  `from_cache=True`. The cached timings come from `baseline-*-cli.json` (December 12, 2:19 am UTC,
  3 parallel jobs), while krapfli ran about 20 hours later with 6 jobs. My same-conditions check
  (1a) suggests this does not flatter krapfli, but it is not an apples-to-apples measurement.
- **Thread leak.** docs/development/EXPERIMENTS.md itself notes the snapshot 4 and 5 entropy stage ignored
  `--threads 1`. In the CSVs krapfli's summed CPU exceeds its wall time (effort 1 dev: 4.8x CPU,
  3.7x wall), which confirms extra threads. This raises krapfli's CPU, so it is conservative.
- The effort 10 rows use snapshot 5 while the effort 1 and 5 rows use snapshot 4. docs/development/EXPERIMENTS.md
  says they differ only from effort 6, and in my runs of snapshot 5 effort 1 and 5 results are
  self-consistent, so this is acceptable.

## 2. Output guarantees

Commands [ran]: `run.py jobs_main.txt 6 main.tsv`. 41 corpus files under 700 KB (one or two per
category and split), 30 adversarial inputs under 1.1 MB, each at `--effort 1, 2, 5, 6, 10
--threads 1`, plus 10 large inputs (four corpus files from 1.9 to 5.3 MB, six synthetic ones just
around and above 4 MiB) at efforts 1 and 2. Baselines: reference `-q 11`, reference `-q 11 -w 22`,
Homebrew `-q 11`. Every output (618 encodes) was decoded with `third_party/build/ref/brotli -d -c`
and compared byte for byte.

Adversarial inputs (`mkadv.py`): empty; 1 byte (`a`, `0x00`, `0xff`); 2 bytes; 100 KB of `a`;
`ab` repeated; a 61-byte random pattern repeated; random and text at 1,008, 1,009, 65,520,
65,521, 65,536, 65,537, 262,145 bytes; a 5,000 byte block repeated at distance 2^w - 16 and 2^w -
15 for w = 16, 18, 20 (window boundary); 4 MiB - 1 random; 4 MiB + 1 random, text, zeros;
4 MiB + 100,000 random; 4.58 MB mixed random and text.

### 2a. Never larger than stock [ran]
Zero violations in 618 encodes. All 618 outputs decode exactly. The E-001 audit's counterexample
(random input of 4 MiB was 7 bytes larger than stock) is fixed: `rand_4M_m1` 4,194,312 vs stock
4,194,312; `big_rand_4Mp1` 4,194,314 vs 4,194,314.

From effort 2, never larger than `-q 11 -w 22`: zero violations.

### 2b. Monotone in effort [ran] [read]
No file was larger at a higher effort for any pair among 1, 2, 5, 6, 10. Efforts 2 and 5 were
byte-identical on all 81 inputs, and 6 and 10 on all 71 small inputs, as `--help` says. In the
CSVs, no file grew from effort 1 to 5, 5 to 10, or 1 to 10 on either split. The snapshot 4 to 5
change made three effort 10 files larger (`pillow-hopper.tif` +147, `ghostscript-tiger.svg` +9,
`world-map-low-res.svg` +3 bytes), which docs/development/EXPERIMENTS.md discloses; that is across versions, not
efforts.

### 2c. Determinism and threads [ran]
`run.py jobs_det1.txt 6`, `jobs_det3.txt 2`, `jobs_det6.txt 1` on 28 small inputs at efforts 1
and 10: a second `--threads 1` run, `--threads 3`, and `--threads 6` were byte-identical to the
first run in all 168 comparisons; `--seed 5` twice was identical in all 56. Seed 5 differs from
seed 0 on 13 of 28 files at effort 10 and none at effort 1. I did not test `--threads 8` (the
default on this machine) because of the 6 core limit, and did not test `--time-limit`, which is
documented as nondeterministic.

### 2d. README Limitations on effort 1: refuted [ran]
README: "Effort 1 on inputs larger than 4 MiB guarantees 'never larger than stock' only, not
'never larger than the window 22 library default'." In my runs effort 1 was larger than
`-q 11 -w 22` on five inputs, all far below 4 MiB: `rand_64k` (65,541 vs 65,540),
`rand_64k_m15` (65,526 vs 65,525), `rand_256k_p1` (262,153 vs 262,150), `farrep_w18`
(262,162 vs 262,150), `farrep_w18_p1` (262,162 vs 262,151). The published CSVs show the same on
`synthetic/random-1m` (dev, 1 MiB) and `synthetic/random-64k` (held-out). The `--help` text is
correct ("only when ... inputs up to 4 MiB whose stock stream is a single meta-block"); the README
paraphrase is wrong. The excess is 1 to 12 bytes on incompressible data.

## 3. File safety

### 3a. Interrupted runs [ran]
`interrupt.py`:
- SIGINT, SIGTERM, SIGKILL two seconds into an effort 10 run on lodash.js: exit codes -2, -15, -9,
  and the output directory was empty each time. The temp file is created only after compression
  finishes (`crates/krapfli-cli/src/fsio/mod.rs`, `write_atomic`).
- Aimed at the write window (effort 1 on a 4.29 MB random input, poll the directory, signal as
  soon as `.krapfli-*.tmp` appears): in 12 of 12 trials (6 SIGINT, 6 SIGKILL) the process died and
  left `.krapfli-PID-NANOS-0.tmp` in the destination directory, 7 times at 0 bytes (partial) and 5
  times at the full 4,294,313 bytes. The named output `out.br` never appeared.

So the `--help` wording ("never leaves a partial output file") holds for the named output file.
The README Limitations sentence "output is written atomically, so no partial file is left" is
false: there is no signal handler, so the `TempFile` drop guard never runs on Ctrl-C, and a hidden
partial file is left behind. The window is short (write plus `fsync`), so users will rarely hit it.

### 3b. Overwrite protection [ran]
`fsafety.sh`, 16 cases. Correct refusals: existing output without `--force` (content kept);
`-o` equal to the input, via `./sub/../`, via a hard link, or via a symlink, all with `--force`;
dangling symlink as output (not followed); directory as output; read-only directory; directory or
missing input; `--recompress --force -o X X`. No temp file left after any refusal.

One gap: `krapfli --force -o victim.txt - < victim.txt` exits 0 and replaces `victim.txt` (152,089
bytes of text) with its 45,781 byte compressed form. Input read from stdin carries no file
identity, so the "never the input" guard cannot fire. It needs `--force`, so this is a caveat, not
a bug most users will hit.

## 4. Safety and verification

### 4a. `forbid(unsafe_code)` [read]
`Cargo.toml` `[workspace.lints.rust] unsafe_code = "forbid"`. krapfli, krapfli-lz, krapfli-opt,
krapfli-cli inherit it (`[lints] workspace = true`); krapfli-verified sets `forbid` itself; four of
them also carry `#![forbid(unsafe_code)]` in lib.rs. krapfli-cref uses `deny` with one
`#[expect(unsafe_code, reason)]` (lib.rs line 24). `grep -rn '\bunsafe\b'` finds no `unsafe`
outside krapfli-cref. Since `forbid` cannot be lowered by an inner `allow`, the claim holds.

### 4b. Lint escapes [read]
`allows.py` parses every `#[allow(...)]` and `#[expect(...)]`, including multi-line ones. Outside
test modules, the only escapes of the strict set are `clippy::disallowed_methods` on small audited
helpers in each crate's `checked.rs` (for example `copy_from_slice` after an explicit length
check, `rotate_right(1)` on a non-empty prefix, `sort_by_key` restricted to integer keys) and
krapfli-cref's `unsafe_code`. No `indexing_slicing`, `arithmetic_side_effects`, `as_conversions`,
`unwrap_used`, `expect_used`, or `panic` escapes exist in library code. The non-test code of
`crates/krapfli/src` contains no `assert!`, `panic!`, `unreachable!`, `.unwrap()` or `.expect(`.
The release profile sets `overflow-checks = true`, which is backed by the
`arithmetic_side_effects` deny.

### 4c. Panics from untrusted input [ran]
The untrusted-input path in the CLI is `--recompress`. `fuzz.py 3000 1 6`: 3,000 mutated streams
(bit flips, truncation, insertion, byte replacement, header flips, random garbage) built from 28
valid streams (reference q11, q5, q1 and krapfli outputs of 8 small files). Results: 2,762 clean
rejections (exit 1), 238 accepted; 0 crashes or signals, 0 timeouts, 0 streams accepted by krapfli
but rejected by the reference decoder, 0 wrong outputs, 0 outputs larger than the input. The
`fuzz/artifacts/` directories hold no crash files (only five `slow-unit` files for `ir_build`).

### 4d. Allocation bounds [ran]
An 809 byte stream (1 GiB of zeros at `brotli -q 5`) passed to
`krapfli --recompress --effort 1 --threads 1 -c` ran for 112 s and reached a maximum RSS of
7,488,520,192 bytes, then succeeded. The defaults are `DEFAULT_MAX_OUTPUT = 1 GiB` and
`DEFAULT_MAX_MEMORY = 4 GiB` (`crates/krapfli/src/error.rs`), so the peak exceeded the default
memory budget by 1.8x. With `--memory-limit 512M` the same stream is refused in under 0.01 s
("output size limit exceeded"). Nothing panics and the allocation is bounded, but the default bound
is large enough that recompressing untrusted streams without `--memory-limit` is a
denial-of-service risk. The README does not say so.

### 4e. Proofs [read]
`grep -rnw -E 'sorry|admit|axiom|native_decide'` over `verification/proofs` finds only comments
stating `native_decide` is not used. Receipts for `peek_bits`, `resolve_short_code`, and
`update_cache` have `status: selected_unit_verified`, empty `taint_reasons`, and only the
standard axioms (`propext`, `Quot.sound`, `Classical.choice`). The source hashes in all three
receipts match the current files in `crates/krapfli-verified/src`. The decoder calls these
functions (`bit_reader.rs` line 66, `distance.rs` lines 148 and 163). Caveats: each receipt is
marked `experimental: True`, uses an "experimental Profile v2 MIR semantics", and lists
"source-to-deployed-binary correspondence" as deferred, and the elaboration ran on Linux, not the
macOS arm64 build used here. "Proven against their compiled Rust" means against the captured MIR,
not the shipped binary. The other four directories (`bit_accumulator`, `kraft_sum`,
`length_tables`, `literal_context_id`) hold only `Model.lean`, which is consistent with the
README's "three functions".

## 5. Limitations and Status

The Status claim ("has never produced a stream larger than stock `brotli -q 11` in any benchmark
run") holds: no row in any `bench/results/exp*.csv` is larger than its baseline [ran].

Material items a user would want that the README omits or misstates:

1. The held-out split is not clean (section 1d).
2. The held-out effort 10 aggregate is one synthetic file (section 1e).
3. Effort 1 can be larger than the window 22 default on small incompressible inputs (2d).
4. A Ctrl-C at the wrong moment leaves a hidden, possibly empty `.krapfli-*.tmp` file (3a).
5. `--force` with stdin input can overwrite the input file (3b).
6. Without `--memory-limit`, `--recompress` of an 809 byte stream used 7.5 GB and 112 s (4d).
7. **The default effort is 10, and effort 10 was never benchmarked above 4 MB.** At effort 5 the
   51 MB `silesia/mozilla` took 921 s wall and 1.24 GB RSS; at effort 10 a 1.4 MB wasm took 254 s.
   Median peak RSS is 3x to 5x stock. None of this is in the README.
8. Efforts 100 and 1000 are advertised in Usage but have no published measurements.
9. Coverage gaps are disclosed, but `docs/QUALITY_BASELINE.md` also records that most mutation
   testing was not run (13 of 16 krapfli shards and all of krapfli-opt) and that the bit I/O
   mutation score (92.22%) is below the 95% critical threshold. That document is a December 11
   snapshot taken while fmt and clippy were failing. I did not rerun the gate.

## What I did not verify

- Efforts above 10, `--time-limit`, `--threads` above 6, and effort 10 on files over 1 MB.
- External decoders other than the reference CLI and the Homebrew CLI (the E-001 audit covered
  five decoders).
- The full quality gate, cargo-fuzz targets, or rebuilding the Lean proofs.
- Decode speed (the CSV decode timings for baselines are cached from a different run and are not
  comparable).

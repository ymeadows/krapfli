# krapfli security analysis

Status: draft 1, written December 11, 2026. Author role: security researcher for the krapfli project.

This document analyzes the security history of Brotli implementations, explains the root cause of each issue at code level, and states how krapfli's Rust design prevents, bounds, or fails to prevent each bug class. It then lists the classes Rust does not prevent, with concrete mitigations and tests. It is written against the "Security requirements" section of `docs/development/PROJECT_REQUIREMENTS.md`.

## 0. Method and evidence legend

Every factual claim carries a tag and a source (URL, commit SHA, or file and line).

| Tag | Meaning |
| --- | --- |
| [V] | Verified in this session from a primary source: source code, a git diff, the GitHub API, the RFC text, or a command I ran locally. |
| [S] | Taken from a secondary source (vendor blog, third-party writeup). Reachable and read, but not independently reproduced. |
| [I] | My inference from verified facts. Treat as a hypothesis to test. |
| [U] | Unverified. Stated only so it can be checked later. |

Primary materials used:

- Upstream clone at `third_party/brotli-upstream`, detached at tag v1.2.1 (commit `db24a98aed38a16de78cc05ca15cdd8dc2a0d92d`), full history, read-only git commands only.
- GitHub advisory database and repository API via `gh api` (queried December 11, 2026).
- RustSec advisory database, shallow clone of `https://github.com/RustSec/advisory-db`, December 11, 2026.
- Shallow clones of `https://github.com/dropbox/rust-brotli-decompressor` (commit `e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e`, December 3, 2026) and `https://github.com/dropbox/rust-brotli` (commit `bd4a1b65d7c3c40bbb681989194598ae989ad8ce`, December 4, 2026).
- RFC 7932 text from `https://www.rfc-editor.org/rfc/rfc7932.txt`.
- Local toolchain experiments with rustc and clippy 1.100.1 (section 4.2).

Limits of this research: I did not build a working exploit, and I did not execute the vulnerable C decoder on a crafted stream. The trigger path in section 2.1 is reconstructed from code and the public writeups. The OSS-Fuzz issue tracker was not reachable in a scriptable way, so section 2.4 lists only what is visible in GitHub issues and git history.

## 1. Executive summary and design rules

The most important finding is that the worst Brotli vulnerability in the corpus (CVE-2026-111497) was not an exotic memory bug. It was a boolean return value that meant two different things ("need more input" and "stream is invalid"), a caller that treated both as "feed me more bytes", and an 8-byte buffer whose bound was enforced only by a debug assertion. Rust's memory safety turns the final write into a panic, but the first two defects (ambiguous status and unbounded retry) port to Rust verbatim, and the Go port of the same logic did hang or panic (section 2.6). krapfli must therefore be designed so those defects cannot be written, not only so that they cannot corrupt memory.

Design rules, in priority order. Each is checkable (section 7 lists the tests).

1. **One status type, three disjoint outcomes.** Decoder steps return `Result<Step, DecodeError>` where `Step` is a closed enum (`Progress`, `Done`, `NeedInput { min_bytes }`). `NeedInput` may be produced only by the bit reader at true end of the available slice. No function returns `bool` or `Option` to mean "failure of unspecified kind". Validation failures are `DecodeError` variants, never `NeedInput`.
2. **No retry loop without a progress proof.** Every loop that re-invokes a step after `NeedInput` must be bounded by a strictly decreasing measure (remaining input bytes, fuel counter) and must fail with a typed error when the measure does not decrease. For `--recompress` and round-trip verification, decode from a complete in-memory slice, so `NeedInput` at end of input is converted to `DecodeError::Truncated` immediately. The streaming "internal 8-byte buffer" design is not needed and must not be copied.
3. **Never let an "unbounded" block counter turn into a status that means "need more input".** krapfli models a single-block-type category with the sentinel `UNBOUNDED_BLOCK = 1 << 24` (`crates/krapfli/src/parse/header.rs`) and `decoders: None`, not with a dedicated counter type. This is safe for two reasons. First, `SplitState::switch` (`crates/krapfli/src/parse/body.rs`) starts with `self.decoders.as_ref().ok_or(Error::BlockSwitch)?`, so exhausting the counter, or any switch on a category with one block type, is a permanent `Error::BlockSwitch` that is decided before any bit is read; it can never be reported as `Error::Truncated`. Second, `decode_body` rejects an insert length larger than the remaining meta-block length with `Error::BlockLength` before it decodes any literal, so the literal loop that exhausted upstream's counter cannot run. A real stream cannot exhaust the counter anyway: a meta-block has at most `1 << 24` bytes, so at most that many literals, at most one command per output byte, and at most one explicit distance per command. Upstream's placeholder (`BROTLI_BLOCK_SIZE_CAP`) is what made the invalid block switch reachable at all (section 2.1, PR #1611). The regression tests are `crates/krapfli/tests/block_switch_regression.rs` (end-to-end streams: `single_type_insert_exceeds_mlen_is_block_length`, `single_type_counter_boundary_at_max_meta_block`, `two_types_insert_exceeds_mlen_is_block_length`, `two_types_block_type_wraps_modulo`, `block_switch_codes_with_out_of_range_symbols_are_format_errors`, each also checking every truncated prefix and the stock v1.2.1 decoder) and the unit tests `exhausted_single_type_counter_is_block_switch_not_truncated` and `single_type_switch_is_block_switch_for_any_counter` in `crates/krapfli/src/parse/body.rs`. Upstream v1.2.1 contains no other decoder or encoder changes relative to v1.2.0 (verified by diffing the tags on December 13, 2026): the tag diff touches only `c/dec/decode.c` and `c/include/brotli/decode.h` (both from commit b418fa8) plus release bookkeeping in `CHANGELOG.md` and `c/common/version.h`.
4. **Guard sinks at runtime, not only sources.** Upstream fixed the source of the bad status in commit 0ed4268, but the sink (`s->buffer.u8[s->buffer_length]`) is still guarded only by `BROTLI_DCHECK` on master (`c/dec/decode.c:2500` at commit `717514a67b3f8abf53365d4471a102a60fff8ef5`) [V]. In krapfli every invariant that protects an index, a size, or a loop bound is a real runtime check returning an error, never a `debug_assert!`.
5. **Every untrusted number is validated before use and used through checked or typed arithmetic.** No bare `as` anywhere. Window bits, metablock length, block counts, Huffman alphabet sizes, context-map sizes, distances, copy lengths, metadata lengths, and input or output sizes all go through `try_from` and `checked_*`.
6. **Every decoder run has an output cap, a work cap, and a memory budget.** Caps apply to round-trip verification too. Window size is capped at the standard maximum (WBITS 10 to 24); large-window headers are rejected by default. Two Rust crates shipped CVEs in 2026 for exactly the missing window cap (section 2.5).
7. **Every optimization loop has a hard budget that is not tied to input-controlled quantities alone.** Raising upstream search limits removes upstream's worst-case bounds (section 4.1). Each new limit needs a documented worst-case complexity and an adversarial test.
8. **The encoder never trusts its own output.** Verification uses a decoder that shares no code with the encoder's model, and CI differentially tests every candidate against the pinned reference decoder in a separate process (never linked into releases).
9. **Panics are bugs, and are also contained.** Lints and fuzzing drive panics to zero. At the process boundary, a panic in a search worker is caught and the best already-validated candidate is still emitted (or a clean error is returned). No panic may unwind across an FFI boundary.
10. **The single permitted FFI/unsafe component (the C baseline encoder) is treated as a hostile-input parser.** Section 4.4 gives the reasons: the upstream encoder has had attacker-reachable memory bugs too. Since December 13, 2026 it is out of the default release binary (section 4.4).
11. **CLI output is data, not text.** Never print untrusted bytes (file names, stream contents) raw to a terminal; never overwrite input; atomic output only.
12. **Security fixes can land silently.** The fix for CVE-2026-111497 sat on upstream master for about eight months under the commit message "Detect and report invalid stream earlier" (section 2.1). krapfli must track upstream correctness commits, not only advisories.

## 2. Case studies

### 2.1 CVE-2026-111497 ("Node2Shell" / "Broccoli2Shell"), GHSA-9v8h-qqgm-4m35

Advisory facts [V, `gh api /advisories/GHSA-9v8h-qqgm-4m35`, https://github.com/advisories/GHSA-9v8h-qqgm-4m35]:

- Published October 22, 2026. CVSS 3.1 vector `AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:H/A:H`, score 9.8, severity critical. CWE listed: CWE-252 (Unchecked Return Value).
- Affects Google Brotli 1.0.3 through 1.2.0 (C decoder, `c/dec/decode.c`). Fixed in 1.0.10, 1.1.1, 1.2.1. The PyPI packages `brotli` (fixed 1.2.1) and `brotlicffi` (fixed 1.2.1.0) are covered.
- Node.js describes it as "An invalid block switch was reported as a temporary need for more input instead of a permanent format error, so the streaming decoder kept appending input bytes to an eight-byte internal buffer" [S, https://nodejs.org/en/blog/vulnerability/october-2026-security-releases].
- Exploitation: CISA KEV listing on October 27, 2026 and in-the-wild probing reported [S, https://broccoli2shell.com, https://ellio.tech/en/blog/node2shell-cve-2026-111497-rce-on-stock-nodejs-builds]. A public proof of concept reportedly gives code execution only on a weakened build and a crash plus limited memory read on standard builds [S, broccoli2shell.com]. ELLIO and Imperva reported shells against stock Node.js builds with per-build offsets [S, ellio.tech]. CWE-787 is added by the secondary sources, not by the GitHub advisory [V/S].

Fixing commits [V, `git show`, GitHub compare API]:

| Commit | Role |
| --- | --- |
| `0ed4268a4401abcb4472096340477cf4af7d1a2b` | Original fix on master, February 27, 2026, message "Detect and report invalid stream earlier." |
| `b418fa81c48262a86a95332b0bc6d62c30aa78b6` | Cherry-pick on the 1.2.x branch. `git log v1.2.0..v1.2.1` is exactly this commit plus `db24a98 prepare for release`. |
| `da9806362874b9bd4b552a3af360b5d6347beb12` | Cherry-pick on the 1.1.x branch (tag v1.1.1 is this commit plus one). |
| `50a9b70a4d5e1443fc40927952276b68fffa83a0` | Cherry-pick on the 1.0.x branch, dated October 21, 2026 (tag v1.0.10 is this commit plus one). |

All four touch only `c/dec/decode.c` and `c/include/brotli/decode.h`. The three backports are not present in the local clone (only 0ed4268 and b418fa8 are), so I confirmed their lineage through `gh api repos/google/brotli/compare/<sha>...<tag>` and read the full diff of 0ed4268 locally.

#### Code-level root cause (v1.2.0 sources, `c/dec/decode.c` unless noted)

The vulnerability needs five conditions to hold together. PR #1611 on google/brotli states the same shape ("relied on 4 things coming together") [V, https://github.com/google/brotli/pull/1611, open as of December 11, 2026].

1. **A magic "unbounded" counter.** At the start of every metablock, `BrotliDecoderStateMetablockBegin` sets `s->block_length[0..2] = BROTLI_BLOCK_SIZE_CAP` (`1U << 24`) and `s->num_block_types[0..2] = 1` (`c/dec/state.c:112-119`, `c/dec/state.h:390`) [V]. That is a stand-in for "never switches". The decoder decrements the counter on every literal, command, and distance (`--s->block_length[0]` at lines 2051, 2071, 2110; `--s->block_length[1]` at 1920; `--s->block_length[2]` at 1854 in v1.2.0) regardless of how many block types exist [V].
2. **The counter can reach zero on a malformed stream.** In a valid stream a metablock holds at most 16 MiB (`1 << 24` bytes, RFC 7932 section 2, line 303 of the RFC text) [V], so a single-type counter starting at `1 << 24` cannot be exhausted. A malformed command can declare an insert length larger than the bytes remaining in the metablock. The decoder subtracts `i` from `meta_block_remaining_len` and runs the whole literal loop before it checks the remaining length (`c/dec/decode.c:2004` subtracts, the `<= 0` check is at line 2122 after the literal loop, in v1.2.0) [V reading, [I] on the exact reachable trigger]. After `block_length[0]` reaches 0 the loop executes `goto NextLiteralBlock`.
3. **The block-switch helper returned a boolean that conflated two meanings.** `DecodeBlockTypeAndLength` was declared `static BROTLI_INLINE BROTLI_BOOL` and began with (the comment is mine):

   ```c
   brotli_reg_t max_block_type = s->num_block_types[tree_type];
   ...
   if (max_block_type <= 1) {
     return BROTLI_FALSE;   /* invalid stream: there is nothing to switch to */
   }
   ```

   and returned `BROTLI_FALSE` again when `SafeReadSymbol` or `SafeReadBlockLength` ran out of input ("need more input") [V, diff of 0ed4268, lines `@@ -1187,7 +1187,7 @@` and `@@ -1197,11 +1197,13 @@`]. Same value, opposite meaning: one is permanent, one is transient.
4. **Callers mapped `FALSE` to "need more input", or ignored it.** The `BROTLI_SAFE(METHOD)` macro (`c/dec/decode.c:1943-1953` in v1.2.0) does:

   ```c
   if (safe) { if (!Safe##METHOD) { result = BROTLI_DECODER_NEEDS_MORE_INPUT; goto saveStateAndReturn; } }
   else      { METHOD; }              /* return value discarded */
   ```

   This is the CWE-252 defect: in "safe" mode the invalid-stream `FALSE` is reported as `NEEDS_MORE_INPUT`; in "unsafe" (fast path) mode it is silently discarded [V]. The fix commit adds an explicit contract comment: "METHOD should return BROTLI_FALSE only in case there is not enough input; in case of 'unsafe' execution ... result is ignored" [V, diff of 0ed4268].
5. **The streaming layer turns "need more input" into "append one more byte" with a debug-only bound.** In `BrotliDecoderDecompressStream` (`c/dec/decode.c:2434-2451` in v1.2.0), when `result == NEEDS_MORE_INPUT` and `s->buffer_length != 0`, and the bit reader has not consumed the buffer, and `*available_in != 0`, the loop does:

   ```c
   BROTLI_DCHECK(s->buffer_length < 8);
   s->buffer.u8[s->buffer_length] = **next_in;
   s->buffer_length++;
   ...
   continue;   /* retry with more data in buffer */
   ```

   `BROTLI_DCHECK` expands to `assert` only when `BROTLI_DEBUG` or `BROTLI_ENABLE_LOG` is defined and to nothing otherwise (`c/common/platform.h:464-470`) [V]. The buffer is declared `union { uint64_t u64; uint8_t u8[8]; } buffer;` followed immediately by `brotli_reg_t buffer_length;` then `int pos;` and `int ringbuffer_size;` (`c/dec/state.h:262-273`), with the comment "Brotli stream format is designed in a way, that 64 bits are enough to make progress in decoding" [V]. That invariant is true for a valid stream and false for the spurious `NEEDS_MORE_INPUT` from step 4: the block switch fails identically on every retry, so each retry consumes exactly one more attacker byte.

Putting it together: on the "safe" path, with the decoder reading from the 8-byte staging buffer, an invalid block switch returns `FALSE`, becomes `NEEDS_MORE_INPUT`, the stream layer appends one more input byte at `buffer.u8[buffer_length]`, retries, fails identically, and repeats. From the ninth byte on, the writes land past `u8[7]`. By the declared field order the next targets are `buffer_length` itself, then `pos`, `ringbuffer_size`, and later state [V layout, I consequence]. ELLIO's analysis says the attacker ends up controlling a displacement relative to the ring buffer and copies attacker bytes there [S, ellio.tech]. The "unsafe" fast path, which discards the result, appears to re-enter the same state without consuming input rather than corrupt memory, so I expect a hang there, not an overflow [I, not executed].

What the fix did [V, full diff of 0ed4268]:

- Changed `DecodeBlockTypeAndLength` and its three `*BlockSwitch` wrappers (literal, command, distance), plus their `Safe*` variants, to return `BrotliDecoderErrorCode` instead of `BROTLI_BOOL`.
- `max_block_type <= 1` now returns the new code `BROTLI_DECODER_ERROR_FORMAT_BLOCK_SWITCH` (-17, previously "reserved") from `c/include/brotli/decode.h`.
- Out-of-input returns `BROTLI_DECODER_NEEDS_MORE_INPUT`, so the two meanings are distinct.
- Added `BROTLI_SAFE_WITH_STATUS`, which propagates any non-success status to `saveStateAndReturn` in both safe and unsafe modes. The three call sites in `ProcessCommandsInternal` use it.
- Added `BROTLI_DCHECK(s->meta_block_remaining_len <= (int)BROTLI_BLOCK_SIZE_CAP)`.

What the fix did not do [V]: the `BROTLI_DCHECK(s->buffer_length < 8)` sink guard is unchanged on master (line 2500 at `717514a67b3f8abf53365d4471a102a60fff8ef5`) and in v1.2.1 (line 2475). The magic counter is also still present; PR #1611 (opened November 4, 2026, still open) proposes not decrementing the counter when only one block type exists. So the repaired design still depends on every future caller returning the right status and on no new path producing a spurious `NEEDS_MORE_INPUT`.

Other implementations of the same logic:

- **Go, github.com/andybalholm/brotli**: GHSA-c9gr-gmg4-2vqv, published October 26, 2026, low severity: "This is the same bug as CVE-2026-111497, but since Go does bounds checking, it is just a panic or infinite loop (potential denial of service)". Affected `< 1.2.7`, patched 1.2.7 [V, `gh api /repos/andybalholm/brotli/security-advisories/GHSA-c9gr-gmg4-2vqv`].
- **Rust, brotli-decompressor** (dropbox): already returns `BROTLI_DECODER_ERROR_FORMAT_BLOCK_SWITCH` for `max_block_type <= 1` (`src/decode.rs:1542-1544` at `e41b4179f5`). Its buffer append is a normal bounds-checked index (`s.buffer[buffer_length] = new_byte`, `src/decode.rs:4870`), preceded by an explicit `UNREACHABLE` error if `buffer_length > buffer.len()` (line 4806), so the worst case there is an error or panic, not memory corruption [V]. Commit `4214f8e272fdf9a4127b8b877ae3a59193116206` (November 4, 2026) additionally stops counting down for single-block-type categories, and a regression test comment cites CVE-2026-111497 (`src/decode.rs` near line 5900) [V]. When the Rust port first got the guard is [U] (the clone is shallow).
- **Java / JavaScript / C# ports**: broccoli2shell.com says they "can't reach the bug" [S, unverified by me].

Classification and lessons:

| Item | Value |
| --- | --- |
| Primary CWE | CWE-252 Unchecked Return Value (advisory). Resulting memory error: CWE-787 / CWE-120 style out-of-bounds write (secondary sources). |
| Enabling design defects | Overloaded boolean; magic sentinel instead of a sum type; retry loop with no progress proof; invariant enforced only by a debug assertion; two parallel code paths ("safe" and "unsafe") that handle the same status differently. |
| Also present as a process lesson | The fix merged February 27, 2026 and shipped October 21, 2026 (dates from `git show` and `CHANGELOG.md` in v1.2.1) [V]. |

How krapfli's design handles this class:

| Defect | krapfli mechanism | Strength |
| --- | --- | --- |
| Out-of-bounds write | `#![forbid(unsafe_code)]` removes the memory-corruption outcome; the equivalent bug is a bounds-check panic or an `Err`. | Strong for memory safety only. |
| Ignored status (CWE-252) | `#[must_use]` on `Result` and on `Step`; `unused_must_use = "deny"`; `clippy::let_underscore_must_use = "deny"` (verified to fire on `let _ = fs::remove_file(..)` in my local test, section 4.2). | Strong against dropping. Does not stop mapping `Err` to the wrong outcome. |
| Conflated meanings | Rule 1: sum-typed `Step` and `DecodeError`. A `bool`-returning validator is rejected in review and by a `clippy::disallowed_types` or custom review checklist item. | Design rule, not enforced by compiler. Needs review plus tests. |
| Spurious retry | Rule 2: in-memory decode, no staging buffer, fuel-bounded loops. | Removes the mechanism. |
| Magic sentinel | Rule 3: `BlockCounter::{Unbounded, Remaining(NonZeroU32)}`. | Removes the mechanism. |
| Debug-only guard | `debug_assert!` banned for safety invariants; `clippy::debug_assert_with_mut_call` is not relevant; enforce by grep in CI (section 7.3). | Convention plus CI grep. |

Regression tests krapfli must carry (section 7.2 has details): a metablock with NBLTYPES equal to 1 in each category and more than `1 << 24` symbols of that category (the cheapest way is a zero-bit Huffman code for literals and a large insert length); a differential test that feeds the same stream whole, in 1-byte chunks, and in random chunk sizes, and requires identical outcomes; and a fuzz target asserting "decoder consumed input is monotonic and bounded by input length".

### 2.2 CVE-2025-6176 (decompression bomb)

Facts [V unless noted]:

- NVD, published October 31, 2025: "Scrapy versions up to 2.13.2 are vulnerable to a denial of service (DoS) attack due to a flaw in its brotli decompression implementation... brotli can achieve extremely high compression ratios for zero-filled data, leading to excessive memory consumption during decompression." CVSS 3.0 7.5 (`AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:H`), CWE-400 (`https://services.nvd.nist.gov/rest/json/cves/2.0?cveId=CVE-2025-6176`, `https://github.com/advisories/GHSA-2qfp-q593-8484`).
- The root cause is not a memory bug in the C decoder. The Brotli format permits extreme ratios, and the Python `Decompressor.process` API had no way to cap output. The fix is in the Python binding: google/brotli merge `67d78bc41db1a0d03f2e763497748f2f69946627` (PR #1234, January 8, 2025) adds an optional `output_buffer_limit` argument and `Decompressor::can_accept_more_data`, with a 107-byte test stream (`tests/testdata/zerosukkanooa.compressed`) that expands to 262,263 bytes. `CHANGELOG.md` for 1.2.0 (October 27, 2025) records it under SECURITY. Scrapy mitigated by requiring brotli 1.2.0 (https://github.com/scrapy/scrapy/pull/7134, `https://github.com/google/brotli/issues/1375`).
- Related Rust bomb and allocation findings in 2026 are in section 2.5.

Class: CWE-400 uncontrolled resource consumption (decompression bomb).

How krapfli bounds it: the Rust language gives no protection; the bound is an explicit design element.

- Decoder API takes a mandatory `Limits { max_output: u64, max_window_bits: u8, max_work: u64, max_metablocks: u32 }`. There is no constructor without limits.
- Round-trip verification uses `max_output = input.len()`. Any extra byte is a failure, so a verification decode cannot be amplified.
- `--recompress` default `max_output` is finite (suggested default 1 GiB, user configurable with a hard compile-time ceiling) and the check happens before each write to the output buffer, not after.
- Memory is accounted through a budget object that every allocation in the decoder consults with `try_reserve`. Because overcommit on Linux and macOS means a successful allocation does not guarantee backing memory [I], the budget is the control; allocator failure is only a backstop.
- CPU bomb variants the format allows, which an output cap alone does not stop [I, derived from RFC structure]: zero-bit prefix codes let a literal or command decode consume no input, so decode time scales with output, not input; many tiny metablocks each force header work (up to 256 block types, large context maps, up to four Huffman groups); long runs of empty metadata metablocks. Therefore the work budget counts header symbols, table-build steps, and output bytes, and `max_metablocks` is capped.
- A bomb also threatens the encoder: a 100 byte `.br` that expands to 1 GiB would feed an hours-long search at high effort. Encoder search budgets must therefore be wall-clock and iteration based (section 4.1), and `--recompress` reports the expansion ratio and aborts above a configurable ratio.

### 2.3 CVE-2020-8927 (integer truncation, inputs larger than 2 GiB)

Facts [V]:

- NVD (published September 15, 2020): "A buffer overflow exists in the Brotli library versions prior to 1.0.8 where an attacker controlling the input length of a 'one-shot' decompression request to a script can trigger a crash, which happens when copying over chunks of data larger than 2 GiB." CWE-130 and CWE-120 (`https://services.nvd.nist.gov/rest/json/cves/2.0?cveId=CVE-2020-8927`). Fixed in 1.0.8 (re-released as 1.0.9). `CHANGELOG.md` entry: "CVE-2020-8927: potential overflow when input chunk is >2GiB".
- Fixing commit: `223d80cfbec8fd346e32906c732c8ede21f0cea6` ("Update (#826)", August 26, 2020), listed in GHSA-5v8v-66v8-mwm7 references.
- Code-level cause, from `git show 223d80c^:c/dec/decode.c` (around line 1366 of the pre-fix file): in `CopyUncompressedBlockToOutput`,

  ```c
  int nbytes = (int)BrotliGetRemainingBytes(&s->br);   /* size_t truncated to int */
  if (nbytes > s->meta_block_remaining_len) { nbytes = s->meta_block_remaining_len; }
  if (s->pos + nbytes > s->ringbuffer_size) { nbytes = s->ringbuffer_size - s->pos; }
  BrotliCopyBytes(&s->ringbuffer[s->pos], &s->br, (size_t)nbytes);
  ```

  `BrotliGetRemainingBytes` returns `size_t avail_in + whole bytes in the accumulator`. When more than 2^31 bytes are available, the cast to `int` yields a negative value, both comparisons are false for a negative `nbytes`, and `(size_t)nbytes` becomes a gigantic length. The fix caps the return value at `1 << BROTLI_LARGE_MAX_WBITS` inside `BrotliGetRemainingBytes` (`c/dec/bit_reader.h`) [V diff].
- RustSec classified the Rust `-sys` wrapper crates as memory-corruption: RUSTSEC-2021-0131 (`brotli-sys`, no patched version) and RUSTSEC-2021-0132 (`compu-brotli-sys`, patched `>= 1.0.9`), both aliasing CVE-2020-8927; RUSTSEC-2021-0131 recommends migrating to the pure Rust `brotli` crate [V, `crates/brotli-sys/RUSTSEC-2021-0131.md`].

Class: integer truncation (`size_t` to `int`) leading to a sign flip and an out-of-bounds copy (CWE-197, CWE-195, CWE-120).

How krapfli's design handles it:

- A truncating `as` cast is a compile-time lint failure: `clippy::as_conversions`, `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap` set to deny. I confirmed locally that `v.len() as u32` fires both `cast_possible_truncation` ("may truncate on targets with 64-bit wide pointers") and `as_conversions` (section 4.2).
- Even if a negative or huge length slips through, a Rust slice operation with a bad length panics or returns an error; it does not write out of bounds. A panic is still a DoS, so the lint matters.
- `overflow-checks = true` in release converts silent wrap-around into a panic. I confirmed `attempt to add with overflow` in a release build with that setting. That is a safety net, not the design: use `checked_*` and return `Err`.
- The requirement to test beyond 2 GiB and 4 GiB is checkable without 4 GiB of RAM: feed the encoder and decoder from a generator (`io::repeat(..).take(n)` style reader) and use sparse or virtual inputs; run unit tests on boundary values 2^31 - 1, 2^31, 2^32 - 1, 2^32, and on a 32-bit target (section 7.2). The upstream encoder also needs this (section 2.4, issue #986 and #1565).

### 2.4 Other findings in google/brotli (C library, tools, bindings)

All entries are [V] from the GitHub API unless noted. "Fixed" means the issue is closed; I did not always confirm the fix commit.

| Item | What | Class | Relevance to krapfli |
| --- | --- | --- | --- |
| Issue #1331 (September 25, 2025, closed) | `BrotliEncoderPrepareDictionary` keeps a pointer to the caller's buffer; freeing it before compressing is a use-after-free, reproduced under ASan. | CWE-416 | A Rust API with lifetimes (or owned data) cannot express this bug. krapfli supports no custom dictionaries (requirements), which removes the surface. |
| Issues #1508 and #1509 (July 21, 2026, closed in August 2026) | #1508: stack overflow in CLI `ParseParams` via unbounded empty-string arguments. #1509: out-of-bounds write in the **encoder**: a base64 detection feature (`BROTLI_PARAM_BASE64_MODE`, commit `037b70e2ad03`, July 14, 2026) appends literal block types without keeping the context map index under 256, then `MoveToFrontTransform` writes `mtf[256]` of a `uint8_t[256]`. Reachable through public API with crafted input. | CWE-121, CWE-787 | Evidence that encoders with attacker-controlled input are real memory-safety targets (section 4). `BROTLI_PARAM_BASE64_MODE` is not in v1.2.1 (`git tag --contains 037b70e2ad03` is empty) [V], so it only matters if the baseline pin moves to master. |
| Issue #1565 (September 28, 2026, closed as NOT_PLANNED) | Automated variant analysis reports two sibling gaps. One: on 32-bit targets `size_t matches_size = 4 * num_bytes;` in `BrotliCreateHqZopfliBackwardReferences` can wrap, then `BROTLI_ALLOC` multiplies again. The same line exists in v1.2.1 (`c/enc/backward_references_hq.c:822`) and on master (line 819) [V]. | CWE-190 | The report is marked "code-confirmed, exec-blocked" and claims `num_bytes` is the full input size; I did not verify that the encoder passes whole-input sizes rather than per-block sizes [U]. Treat as a hypothesis. It argues for 64-bit-only baseline builds and an input size cap for the C encoder. |
| Issue #1606 (October 30, 2026, open) | With `BROTLI_ENCODER_CLEANUP_ON_OOM` in `-DNDEBUG` builds the encoder `MemoryManager` can write past `m->pointers[256]` because the capacity check is a `BROTLI_DCHECK`. | CWE-787, DCHECK-only guard | Same "debug-only guard" pattern as the CVE. |
| Issue #986 (November 2, 2022, closed) | `(uint32_t)(ip_end - next_emit)` truncation in `compress_fragment_two_pass.c`. | CWE-197 | Positions and lengths in the encoder hot paths. |
| Issue #1546 (September 11, 2026, open) | Java decoder wraps large-window distance bases in `int` and mis-decodes where C rejects. Reporter says correctness only. | CWE-190, conformance | Confirms the risk of differences between decoders on edge-case distances. krapfli must reject, not wrap. |
| PR #1538, merge `90f359c83bedc63f7d6c60a7dea415aa210ac299` (November 25, 2026) | CLI: `brotli -f -o F F` opened the output with `O_TRUNC` before reading the input and emptied the file. Fix compares `st_dev` and `st_ino`. | CWE-367 class, data loss | Directly mirrors krapfli's "never overwrite input" requirement. |
| Commits `c301cd5cfe`, `a41c94c5a4` (November 25, 2026) | Upstream now attests release assets. | Supply chain | Template for krapfli release provenance. |
| `SECURITY.md` in upstream (`0ff6073`, January 3, 2023) | Reports go to https://g.co/vulnz, response within 5 working days. | Process | Model for `SECURITY.md`. |
| OSS-Fuzz project `projects/brotli` | Present, sanitizers address, memory, undefined, architectures x86_64 and i386, `file_github_issue: True` (https://github.com/google/oss-fuzz/tree/master/projects/brotli). Historical OSS-Fuzz issue IDs (for example issue #1030 "OSS-Fuzz issue 60394") exist. | Fuzzing | I could not enumerate the OSS-Fuzz tracker; the list of historical fuzz findings is incomplete [U]. |

Also in the upstream git history between v1.0.0 and v1.2.1 I searched commit messages for overflow, fuzz, security, crash and found only housekeeping (`bfa15d4` "fuzz: make target resist allocation failures", `223d80c`, `36ac0fe` CIFuzz, and similar). Many security-relevant fixes use neutral messages (CVE-2026-111497 is the example), so message search is not a complete method.

### 2.5 Rust ecosystem: RustSec and the pure-Rust implementations

RustSec entries that mention Brotli [V, `crates/*/RUSTSEC-*.md` in a shallow clone of advisory-db taken December 11, 2026]:

| Advisory | Crate | Problem | Class |
| --- | --- | --- | --- |
| RUSTSEC-2021-0131 | `brotli-sys` | C library CVE-2020-8927 bundled, no patch. | CWE-197 truncation in bundled C. |
| RUSTSEC-2021-0132 | `compu-brotli-sys` | Same, patched `>= 1.0.9`. | Same. |
| RUSTSEC-2026-0448 (CVE-2026-128242, GHSA-qph8-7859-gq2f, November 6, 2026) | `actix-http` | `Decoder` expands compressed bodies (gzip, deflate, Brotli, Zstandard) before callers can enforce a limit. Patched `>= 3.20.1`. | Decompression bomb. |
| RUSTSEC-2026-0455 (GHSA-7p9w-p5qm-5gc5, November 6, 2026) | `actix-http` | The decoder accepts the non-standard **large-window** Brotli format; "An 850-byte request can cause this allocation" of about 1 GiB before output limits apply. Patched `>= 3.20.3`. | Allocation sized from a header field. |
| RUSTSEC-2026-0348 (CVE-2026-123610, GHSA-h2v8-394m-p7vv, October 14, 2026) | `rustls` (optional `brotli` feature) | Certificate decompression bounded output but accepted a peer-selected history window; "a five-byte header could cause an allocation of 1 GiB". Patched `>= 0.23.46`. | Allocation sized from a header field. |

No RustSec advisory exists for `brotli` or `brotli-decompressor` themselves, and `ls crates | grep -i brotli` shows only the two `-sys` crates [V]. That absence is not evidence of safety: the issue trackers show a steady stream of panics and logic faults that do not become advisories.

Relevant issues in `dropbox/rust-brotli` and `dropbox/rust-brotli-decompressor` [V via `gh issue view`]:

| Issue | Finding | Lesson |
| --- | --- | --- |
| rust-brotli #53 (April 20, 2021, open) | "Multiple runtime panics can be triggered by constructing malformed data structures or function arguments." Public encoder functions panic on out-of-range parameters. | Public API taking raw integers needs validated types. |
| rust-brotli #272 (October 16, 2026, open) | Fuzzer found several panics when running random public functions, for example index out of bounds in `BrotliConvertBitDepthsToSymbols` on empty slices. | Panics in encoder internals are live. |
| rust-brotli #247 (May 28, 2026, closed June 14) | `BroCatli::shift_and_check_new_stream_header`: unsigned subtraction `num_bytes_read - whole_byte_source` can underflow on a 4-byte crafted header, found because a metadata skip length was trusted without checking the bytes exist. | Unsigned underflow from an untrusted length. In a release build without overflow checks this would wrap, with them it panics. |
| rust-brotli #245 | `BroCatli::deserialize_from_buffer` accepts out-of-range state fields, causing release-mode panics later. | Validate on deserialize. |
| rust-brotli #248 | `Broccoli*` FFI exports lack `catch_panic`, so panics unwind across `extern "C"`. | Panic at an FFI boundary. |
| rust-brotli #249 | `SIGSEGV` when a caller-supplied `alloc_func` returns NULL. | Unsafe FFI plus allocator callbacks. |
| rust-brotli #257 (June 27, 2026, closed) | `unsafe impl Send for SendableMemoryBlock<T>` without `T: Send`, a soundness hole reachable from safe code; found by an AI-assisted unsafe review. | Why `forbid(unsafe_code)` is stronger than "mostly safe". |
| rust-brotli #258 | `BroCatli` reports success but produces a stream that fails to decompress. | An encoder-side logic error producing an invalid stream. |
| rust-brotli #280 | Encoder panics with a custom dictionary at a 1-byte copy at the dictionary boundary. | Edge-case panic in encoder. |
| rust-brotli-decompressor #13, #21 | `Option::unwrap()` on `None` in `error_if_invalid_data.take().unwrap()`, whenever the input is invalid. | A panic reachable by invalid input in a "safe" decoder. |
| rust-brotli-decompressor #24 (2023) | "subtract with overflow in `BrotliDecompress`", found by OSS-Fuzz through the suricata project. | Debug-build overflow panic means release-build silent wrap. |
| rust-brotli-decompressor #106 (December 7, 2026, open) | After the first `Err`, the `std::io` wrappers return `Ok(0)` and `Ok(())` on later calls, because the error is stored in `Option` and `take()`n once. "A caller ... sees a truncated or corrupt stream as a short, complete one." | A Rust-native CWE-252 analog: error state is forgotten. krapfli's error type must be sticky (section 7.1). |
| rust-brotli-decompressor feature `unsafe` | "--features=unsafe turns off array bounds checks and memory initialization" (Cargo.toml description). The crate gate is `#![cfg_attr(not(any(feature="unsafe", feature="ffi-api")), forbid(unsafe_code))]` (`src/lib.rs:12`), with 71 occurrences of `unsafe` in `src/*.rs` [V]. | Default builds are safe; unsafe is a feature flag that downstream crates can enable transitively. `cargo geiger` and `cargo tree -f '{p} {f}'` must be part of dependency review. |

Take-away: a pure-Rust Brotli implementation eliminates the memory-corruption outcomes but historically shipped panics, forgotten errors, unbounded allocation from a header field, and integer underflow. These are the classes krapfli must engineer against, as covered in section 4.

### 2.6 Go and other ports

- `github.com/andybalholm/brotli`: GHSA-c9gr-gmg4-2vqv (section 2.1). Bounds checking turned the overflow into a panic or infinite loop. That is the same outcome krapfli would get from the CVE logic if it were ported without the status-type discipline of rule 1.
- Java decoder issue #1546 (section 2.4) is a conformance divergence from signed arithmetic.
- JavaScript and C# ports: no advisories found in `gh api "/advisories?affects=brotli"` for ecosystems npm, maven, nuget, go, composer, rubygems (empty result sets), but the search is by package name substring and is incomplete [V for what I ran, U for completeness].

### 2.7 Summary table

| Issue | Class (CWE) | Upstream fix | Rust makes impossible | Rust bounds but does not remove | krapfli action |
| --- | --- | --- | --- | --- | --- |
| CVE-2026-111497 | 252, 787 | Typed status, new error -17 (0ed4268 and three backports) | The memory write | The hang or panic from a retry loop | Rules 1 to 4 |
| CVE-2025-6176 | 400 | Python output cap (67d78bc) | Nothing | Everything: needs explicit caps | Rule 6, `Limits` |
| CVE-2020-8927 | 197, 120 | Cap in `BrotliGetRemainingBytes` (223d80c) | The overflowing copy | Panic on bad length; `as` truncation | Deny casts, checked math, >4 GiB tests |
| #1509 encoder OOB | 787 | Fixed Aug 2026 (commit not identified) | The write | Panic on the bad index | Encoder fuzzing, bounded block-type counts |
| #1565 32-bit wrap | 190 | Not planned | The overflow outcome | Unchecked `*` panics or wraps depending on build | `checked_mul`, 64-bit targets for the C baseline |
| #1331 UAF | 416 | Closed | The bug class | Nothing | No custom dictionary support |
| actix and rustls window allocations | 770, 400 | Window cap and limits | Memory corruption | The allocation itself | Reject large-window, cap WBITS |
| rust-brotli-decompressor #106 | Forgotten error | open | Nothing | Nothing | Sticky error state |

## 3. What Rust does and does not give krapfli

| Bug class | Rust without further work | With the krapfli policy |
| --- | --- | --- |
| Out-of-bounds read or write, use-after-free, uninitialized read, data race | Prevented in safe code. | `forbid(unsafe_code)` in every krapfli crate; one isolated FFI component (section 4.4). |
| Unchecked return value | `Result` and `Option` are `#[must_use]`; discarding warns. | `unused_must_use` and `let_underscore_must_use` denied. Wrong mapping of errors is not detected. |
| Integer overflow | Debug builds panic, release builds wrap by default. | `overflow-checks = true`, `arithmetic_side_effects` denied, `checked_*` and `try_from`. |
| Integer truncation by `as` | Silent. | Cast lints denied; `as_conversions` denied. |
| Panics | Not prevented; they are the new DoS. | Panic lints, fuzzing, catch at the process boundary. |
| Stack overflow | Process abort (safe, but still DoS). | Iterative algorithms, explicit depth limits, small-stack tests. |
| Unbounded allocation or output | Not prevented. | `Limits`, `try_reserve`, budget object. |
| Algorithmic complexity | Not prevented. | Budgeted loops, adversarial benchmarks (section 4.1). |
| Logic errors (invalid stream, wrong output) | Not prevented. | Verification decode, differential testing. |
| Filesystem races, symlinks, terminal injection | Not prevented. | Section 5. |
| Supply chain | Not prevented; `forbid(unsafe_code)` does not cover dependencies or build scripts. | Section 6. |

## 4. Encoder-specific analysis and classes Rust does not prevent

### 4.1 Algorithmic complexity in the search (the main encoder DoS)

Threat: a file chosen by an attacker makes krapfli run for hours or exhaust memory, even though every individual operation is memory safe. The requirement already accepts 10x to 1000x slower than quality 11, so the budget must be explicit and absolute.

Evidence from upstream:

- Upstream bounds match search work with fixed constants: `MAX_TREE_SEARCH_DEPTH 64` and `MAX_TREE_COMP_LENGTH 128` for the binary-tree hasher (`c/enc/hash.h:229-230`), and the loop `for (depth_remaining = MAX_TREE_SEARCH_DEPTH; ; --depth_remaining)` terminates at depth 0 (`c/enc/hash_to_binary_tree_inc.h:144`). `MAX_NUM_MATCHES` is `64 + MAX_TREE_SEARCH_DEPTH` (`c/enc/hash.h:236`) [V].
- Upstream hashes use a fixed, unseeded multiplier: `kHashMul32 = 0x1E35A7BD` (`c/enc/hash_base.h:20`) and `kHashMul64` [V]. An attacker who knows the multiplier can construct many positions that map to the same bucket. That is the classic hash-flooding recipe; upstream tolerates it only because the depth cap bounds the damage [I].
- The Zopfli stage uses a distinct "infinity" cost sentinel (`kInfinity = 1.7e38f`, `c/enc/backward_references_hq.c:33`) with `REQUIRES: cost < kInfinity` comments [V]. Float cost models can produce non-finite values or ties; krapfli's iterative cost-model refinement must treat NaN and infinity as errors.

Why krapfli is more exposed: the requirements say to raise or remove these limits ("Do not assume that increasing a constant is safe"). Removing the depth cap turns the match finder into worst-case quadratic or worse on inputs with long repeats or crafted collisions.

Concrete threats and mitigations:

| Threat | Mitigation | Test |
| --- | --- | --- |
| Hash-flooding of match finder buckets or chains | Per-run random hash multiplier derived from the deterministic seed (determinism is preserved because the seed is an input), plus a hard cap on candidates examined per position and per block. Report the cap hits in statistics. | Generate inputs that collide under the upstream multiplier; assert time per MiB stays within a constant factor of a random input. |
| Highly repetitive input (long runs, `a^n`, de Bruijn-like, period-k strings) | Run-length and periodicity shortcuts; cap on chain length; cap on matches per position. | Benchmarks on `a^(2^24)`, `(ab)^n`, Fibonacci strings, all zeros, with an assertion on wall time and memory. |
| Optimal-parse state explosion (multi-state parsing) | Fixed maximum number of states and candidates per position, documented as an O(n * C) bound. | Property test that nodes allocated is at most C * n + small constant. |
| Iterative re-optimization never converging | Iteration cap and an epsilon cost-improvement stop; retain best candidate. | Fuzz with a mocked cost model returning NaN, infinity, and oscillating costs. |
| Time limit ignored in inner loop | Check a cheap monotonic clock every N operations; the deadline check is in every loop that is not trivially bounded. Use `Instant` (monotonic); beware `Instant` arithmetic panics, use `checked_duration_since`. | Test with a 1 ms limit on large inputs and assert return within a small multiple. |
| Memory growth in search structures | Allocate under `try_reserve` against the same budget used by the decoder; thread count multiplies memory, so budget is shared across threads. | Run with a tiny budget and assert a clean error, not an abort. |
| Thread panics or stalls | Join with timeout semantics; a worker panic is contained, the main thread emits the best validated candidate or a baseline. | Inject a panic in one worker and assert output is valid and identical to the best candidate. |

### 4.2 Classes Rust does not prevent: panics, arithmetic, lints, and their gaps

I ran a local experiment (rustc and clippy 1.100.1, macOS arm64) with the lint set below at `deny`.

Lints that fired on deliberately bad code [V local]: `clippy::arithmetic_side_effects` (division by a variable and addition), `clippy::cast_possible_truncation`, `clippy::as_conversions`, `clippy::indexing_slicing`, `clippy::integer_division`, `clippy::let_underscore_must_use`, `clippy::print_stdout`. All lint names I tried were accepted by clippy 1.100.1: `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `unreachable`, `todo`, `unimplemented`, `arithmetic_side_effects`, `cast_possible_truncation`, `cast_sign_loss`, `cast_possible_wrap`, `as_conversions`, `let_underscore_must_use`, `string_slice`, `print_stdout`, `print_stderr`, `exit`, `mem_forget`, `dbg_macro`, `unwrap_in_result`, `panic_in_result_fn`, `large_stack_arrays`, `large_stack_frames`, `disallowed_methods`, `missing_panics_doc`, `integer_division`.

Lint gaps [V local]: the following panicking calls passed all of those denied lints without a single diagnostic: `slice.copy_from_slice(other)` (panics on length mismatch), `slice.split_at(k)`, `Vec::insert(k, x)`, `Vec::drain(k..n)`, `slice.chunks(0)`, `vec![0u8; n]`, `Vec::with_capacity(n)`. They panic on bad arguments (or abort on allocation failure) and are not caught by `indexing_slicing`. Mitigation: a `clippy.toml` `disallowed-methods` list that bans these and offers checked alternatives (`get`, `split_at_checked`, `try_reserve` plus `extend_from_within` or `resize`, `chunks_exact` with a validated non-zero size), enforced by `-D clippy::disallowed_methods`.

Allocation behavior [V local]: `Vec::try_reserve_exact(1 << 46)` returned `Err("memory allocation failed because the memory allocator returned an error")` as expected. The infallible constructors (`vec![..; n]`, `with_capacity`) either panic on capacity overflow or call the allocation error handler, which aborts the process and cannot be caught by `catch_unwind` [I from std documentation, not tested here]. My attempt to demonstrate the abort with `Vec::with_capacity(1 << 46)` did not abort (the allocation was probably elided or lazily satisfied), so I have no local evidence either way.

Overflow behavior [V local]: with `[profile.release] overflow-checks = true` a release binary panics with "attempt to add with overflow" instead of wrapping. This converts silent corruption into DoS, so it is a safety net only.

Panics: requirements deny `unwrap`, `expect`, `panic`, `indexing_slicing`, `unreachable`, `todo` outside tests. Add:

- Ban the gap methods above.
- Panic containment: build release with `panic = "unwind"` (not `abort`) so a worker panic can be caught at the thread join and the best validated candidate still delivered. Trade-off: unwinding is slower and larger; the contained-failure behavior is worth it for a batch compressor. If `panic = "abort"` is chosen later, a panic in a worker loses all work, and that must be documented.
- No `extern "C"` function may be reachable from a panicking path without `catch_unwind` (rust-brotli #248 is the cautionary example).
- Fuzz harness treats any panic, abort, timeout, or out-of-memory as failure, and runs with debug assertions and overflow checks on.

Test ideas for this class:

1. Lint canary job: a directory of intentionally bad snippets (`as` cast, unwrap, indexing, `let _ =` on a `Result`, each gap method). CI compiles each and fails if any compiles clean. This detects a silently renamed or removed lint after a toolchain bump. The pinned toolchain is already required; the canary also validates the pin.
2. Property tests (`proptest`, or a hand-rolled generator to avoid a dependency) over decoder header fields at boundary values.
3. Fuzz targets named in the requirements: encoder, recompression decoder, CLI argument and I/O layer. Add a structure-aware target that mutates valid krapfli output, since random bytes rarely reach deep decoder states (the CVE's trigger needed a well-formed header before the bad block switch).

### 4.3 Resource exhaustion, input size hints, and crafted `.br` input

Allocations sized from untrusted data, with sources in the Brotli format [V from RFC 7932 and upstream sources unless marked]:

| Field | Source | Hazard | Rule |
| --- | --- | --- | --- |
| WBITS | Stream header, RFC says 10..24 (RFC section 9.1, line 1697). Large-window extension (non-standard, up to 30 bits) is accepted by several decoders. | Window allocation. A five-byte header caused 1 GiB allocations in rustls and actix (section 2.5). | Reject large-window headers by default. Allocate the ring buffer incrementally, never to full window size up front. `Limits::max_window_bits` default 24. |
| MLEN | Metablock header, up to 16 MiB each (RFC line 303). | A stream can contain unboundedly many metablocks. | Cap total output and metablock count. |
| NBLTYPES per category | Up to 256 (alphabet NBLTYPES + 2, RFC lines 1215-1223). | Tree and table sizes, context maps (64 times NBLTYPESL, 4 times NBLTYPESD). | Charge table-build work to the work budget. |
| Metadata block length | MSKIPBYTES in the header. | Skipping reads beyond input (rust-brotli #247 was a bug here). | Check skip length against remaining input with `checked_add`. |
| Size hint from the CLI or API | Encoder parameter (upstream `BROTLI_PARAM_SIZE_HINT`, `c/enc/encode.c:87`). | An attacker-influenced hint (for example from `Content-Length` or a stat size on a growing or special file) can request huge preallocation. | A hint is advisory and clamped to `min(hint, actual_input_len_known, memory_budget)`. Never size an allocation from a hint without `try_reserve` under budget. |
| Input length from `stat` | Special files report 0 or a huge size, `/dev/zero` is infinite. | Unbounded read. | Read through a bounded reader with `--max-input-size`; reject non-regular files unless stdin is explicitly requested; apply the same cap to stdin. |
| Output size calculation | `BrotliEncoderMaxCompressedSize` shape: `input + (input >> 14) * 4 + 6`, with overflow returning 0 (`c/enc/encode.c:1226-1233`) [V]. | Overflow in size arithmetic. | `checked_add` and `checked_mul`, return `Err(TooLarge)`. |
| Positions in hash tables | `u32` in many Brotli hashers. | Inputs above 4 GiB wrap positions. | Process in windows with relative positions, or cap input at a documented maximum (suggest 2 GiB until >4 GiB tests are in place). |

Crafted `.br` input to `--recompress`:

- The recompression decoder is an attack surface before any encoder code runs. It must be a strict decoder: reject every stream the reference decoder rejects (requirement), and never emit output for such a stream. Differential-fuzz it against the pinned upstream decoder in a separate process in CI (not linked into release builds). Where the two disagree, the stricter result wins until the disagreement is understood.
- Recompression must verify, after the optimized stream is produced, that decoding it yields exactly the bytes of decoding the input, using both decoders in CI and krapfli's own decoder at runtime.
- Cases that must be rejected or bounded: trailing bytes after the final metablock; multiple concatenated streams (decide policy: upstream `brcat` accepts concatenated streams in 1.2.0 per `CHANGELOG.md` [V]); streams that use large-window or custom-dictionary features; non-minimal or odd padding that the reference decoder rejects (`BROTLI_DECODER_ERROR_FORMAT_PADDING_*`).
- A bomb is processed as a bomb (section 2.2): ratio limit and output cap before the encoder starts. Decode and encode share one memory budget.

Tests: truncated at every byte offset; each bit flipped; metablock count above cap; zero-bit-Huffman bombs; large-window header; metadata with an oversized skip length; trailing garbage; concatenated streams. Each must return a typed `Err` within a fixed time and memory limit, asserted by the test harness (run in a thread with a deadline and a counting allocator or the budget object).

### 4.4 The C baseline encoder and the unsafe boundary

Status (December 13, 2026): the default release binary no longer contains the C encoder. Its
seeds come from `krapfli-seed`, a safe Rust encoder adopted from mbrotli whose output is
byte-identical to the C encoder v1.2.1 at qualities 10 and 11. The C encoder (`krapfli-cref`)
is a dev-dependency used as the oracle in tests, fuzzing (`fuzz/fuzz_targets/seed_diff.rs`),
and benchmarks, and is linked into the CLI only with the `cref` feature. The exposure described
below therefore applies to that feature build and to the test infrastructure, not to the
shipped binary. In its place, `krapfli-seed` brings a different exposure: adopted Rust that
since December 16, 2026 is held to the workspace lint table (saturating arithmetic and total
slice access), so a bug there produces a wrong stream rather than a crash; krapfli decodes and
compares every candidate stream, so a wrong stream is rejected. It is not memory corruption. `docs/development/SEED_ENCODER_AUDIT.md`
reviews it.

The requirements permit exactly one FFI component: the unmodified upstream C encoder, as a subprocess or dedicated crate. This is the largest remaining memory-safety exposure, and the evidence is that the C encoder has had attacker-reachable defects (section 2.4): out-of-bounds write via crafted input in #1509 (an unreleased feature), use-after-free on a prepared dictionary (#1331), a debug-assertion-only bound in the OOM path (#1606), and a claimed 32-bit multiplication wrap (#1565, unverified).

Controls:

1. Prefer the **subprocess** form to the linked-library form: a crash or memory corruption stays outside the krapfli address space. Run it with resource limits (`setrlimit` on address space and CPU time through a wrapper, or a container), no network, a scratch directory, and a stripped environment. A wrapper that needs `unsafe` or `libc` to set rlimits belongs in the same isolated component, not in the main crates.
2. Execute only an absolute path to a binary built by krapfli's own pinned, hash-verified vendoring step, never a `PATH` lookup, and verify the binary's SHA-256 before each run.
3. Restrict the parameters passed: no custom dictionaries, no experimental parameters, fixed `lgwin <= 24`, input size capped below 1 GiB, 64-bit targets only.
4. Treat the subprocess's output as untrusted: validate it with krapfli's decoder before using it as a baseline, exactly like any candidate.
5. Fuzz the component's boundary (input to baseline-output validation) separately, with a crash in the subprocess treated as an expected, handled error.
6. If linked rather than spawned: `cargo geiger` reports the unsafe count, Miri is not applicable to C, so run the C code under ASan and UBSan in CI against the corpus, and keep the crate `#![deny(unsafe_op_in_unsafe_fn)]`, with every `unsafe` block carrying a justification and a test. The requirement for an Anneal proof of UB-freedom applies only to krapfli's own unsafe code; it cannot cover the C library.
7. krapfli must build and work without this component; CI runs the whole test suite in both configurations.

### 4.5 Stack overflow via recursion

Rust stack overflow aborts the process (safe, but a DoS). Brotli structures that invite recursion: Huffman tree walks, binary-tree match finders (upstream uses an iterative loop with an explicit depth budget), block splitting, any divide-and-conquer clustering, and parsers of nested state.

Mitigations: iterative algorithms with explicit stacks of bounded size; a documented maximum depth for any recursion that remains; spawn worker threads with `thread::Builder::stack_size` set explicitly (the default for spawned threads is a platform value, 2 MiB on typical Linux builds [I]) so behavior does not depend on the environment; `clippy::large_stack_arrays` and `large_stack_frames` denied.

Test: run the full encoder and decoder on adversarial inputs in a thread with a deliberately tiny stack (for example 128 KiB) and assert completion. A test passing at 128 KiB leaves a margin at the production size.

### 4.6 Logic errors that produce invalid or wrong streams

Memory safety does not protect correctness. Examples in the Rust ports: rust-brotli #258 (success reported, invalid stream) and #217 ("catbrotli gives incorrect output `!hllo` vs `hello`") [V titles]. For an encoder whose first hard requirement is a valid RFC 7932 stream, this is the highest-probability failure.

Controls beyond the requirements:

- Independence of the verifier: the verification decoder must not reuse the encoder's tables, cost model, or bit writer. A shared bug (for example a wrong extra-bits table) would be encoded and decoded consistently and the round trip would pass. CI therefore also decodes every test output with the pinned reference decoder in a separate process and with at least one independent third-party decoder (for example the pure Rust `brotli-decompressor`, as a dev-dependency, which is not linked into releases).
- Command-replay validator (requirement 8.2, item 4) built from the RFC text, separately from the decoder.
- Property: `decode(encode(x)) == x` for all x, plus `len(output) <= len(baseline)` with the baseline always retained (requirement: "retain the smallest valid output").
- Determinism test: the same input, seed, and budgets give byte-identical output across runs and thread counts. A nondeterministic data race is impossible in safe Rust, but nondeterministic iteration order (for example `HashMap` with random seed) is not; ban `HashMap` iteration in output-affecting code or use a fixed hasher.
- Float determinism: cost models use floating point; results can differ between platforms and compilers. Pin the toolchain and avoid `fast-math` style assumptions; consider integer or fixed-point costs where determinism across machines is required. [I]

### 4.7 Decoder behavior hazards for outputs (not only inputs)

Different valid streams decode with different speed and memory (requirement 8.5). A security-relevant case: an encoder that produces a legal but pathological stream (for example huge window or many tiny metablocks to save a few bytes) could make downstream decoders slow or memory hungry, which is an availability harm to every consumer of a CDN asset. Add a "decoder cost guard": krapfli output must satisfy documented bounds on window bits (default 22 or less, as chosen by the project), metablock count, and block-type counts, and the verification decoder runs with the strictest limits a browser-class decoder would apply. [I]

## 5. CLI and file handling

| Threat | Mitigation | Test |
| --- | --- | --- |
| Overwriting the input (data loss; upstream hit this in PR #1538) | Compare `(st_dev, st_ino)` of input and output before opening the output; also refuse output paths that resolve to the input through hard links or symlinks; never open the final output path with `O_TRUNC`. | Same path, symlink to input, hard link to input, relative versus absolute path forms. |
| Partial or corrupt output on failure | Write to a temp file in the same directory as the final path, created with `create_new(true)` (O_EXCL) and mode 0600, flush and `sync_all`, then `rename` over the destination; remove the temp on every error path. | Kill the process at injected failure points; assert either the old file or the full new file exists, never a partial one. |
| Symlink races on the output location | `rename` replaces the destination name itself and does not follow a symlink at the destination, but the directory component can be swapped. For untrusted directories use `O_NOFOLLOW` on the temp creation (needs a constant from `libc` or `rustix`, no `unsafe` in krapfli) and refuse to write into world-writable sticky directories without an explicit flag. | Race harness that swaps a path component for a symlink during the run. |
| Output permissions | Create temp with 0600; copy permission bits from the input only when explicitly requested; never widen. | Check mode after the run. |
| Non-regular or infinite inputs (`/dev/zero`, FIFOs, huge sparse files, `/proc` files) | `--max-input-size`; reject non-regular files unless `-` (stdin) is given; apply the same cap to stdin. | Feed `/dev/zero` and assert a bounded error. |
| Writing binary data to a terminal | Refuse to write compressed data to a TTY unless forced. [I: upstream behavior not verified] | Run with a pty. |
| Terminal escape injection | Untrusted strings (file names from a directory walk, error text derived from stream contents) are printed through a single `sanitize` function that escapes control characters and non-UTF-8 (`char::escape_default` style or `{:?}`); `print_stdout` and `print_stderr` are denied crate-wide so all output goes through that layer. Stream contents are never echoed. Statistics go to stderr or a file, never interleaved with `-c` data on stdout. | File named `\x1b]0;x\x07.js`, a name with newline and carriage return, invalid UTF-8; assert no raw `0x1b` byte in stderr. |
| Argument parsing abuse | Parse into typed values, reject unknown units, cap numeric options with checked conversions (`--memory-limit 2G` must not overflow on `G` times 2^30 as `u32`). Upstream's CLI had a stack overflow from many empty arguments (#1508). | Fuzz target on argv (exists in requirements). |
| Reading from and writing to the same pipe or file descriptor | Detect when stdin and stdout refer to the same file. | `krapfli - < f > f`. |
| Signal interruption (Ctrl-C) leaving temp files | Document stale-temp naming (`.krapfli-tmp-<random>`), clean up on normal and error exits; decision taken: the `signal-hook` crate with default features off is used for SIGINT and SIGTERM cleanup (`crates/krapfli-cli/src/signals.rs`), so the workspace keeps forbidding `unsafe` in its own code while the dependency contains the signal-handling `unsafe`. | Interrupt test. |
| Decompression-bomb via `--recompress` file | Section 2.2 and 4.3. | Bomb corpus. |

## 6. Supply chain and process

Evidence that this matters here: the 2026 advisories show that transitive consumers (Node.js, PyPI wheels, Palo Alto, Apple, rustls via `brotli` feature, actix) inherited the bug or the missing limit through bundled or optional dependencies. broccoli2shell.com lists bundled copies that stayed vulnerable for weeks [S], and one project regressed by replacing a patched copy with a stock 1.2.0 [S].

Controls (all checkable in CI):

1. **Dependencies**: justify each in `DEPENDENCIES.md`. Pin exact versions in `Cargo.toml` where practical, commit `Cargo.lock`, build with `--locked`. CI runs `cargo deny check` (advisories, licenses, bans, sources) and `cargo audit`. `cargo vet` records audits; imports from trusted audit sets are listed explicitly.
2. **Features**: pin and review features of every dependency; fail CI if a dependency gains an `unsafe`-style feature (the `unsafe` feature of `brotli-decompressor` is the cautionary example) using `cargo tree -e features`.
3. **`forbid(unsafe_code)` does not cover dependencies, build scripts, or proc macros.** The requirement bans build scripts and proc macros that download or execute external content. Also record every proc-macro and build-script crate in the dependency tree (`cargo metadata`), because proc macros run arbitrary code at build time. Keep the tree minimal and prefer hand-written code for `Display` and `Error` impls over derive crates where that is cheap. `cargo geiger` tracks dependency unsafe counts.
4. **Vendored upstream C code** (`third_party/brotli-upstream`, v1.2.1 commit `db24a98aed38a16de78cc05ca15cdd8dc2a0d92d`): record the commit and a tree hash; CI verifies the vendored tree matches. The pin must be moved only after reading upstream's `SECURITY` entries and any commit touching `c/enc`. The v1.2.1 tag predates several encoder fixes in master (for example #1509's fix and #1606's open state), so track master's encoder commits for security relevance. The decoder from this tree must never be built or linked (requirement).
5. **CI**: pin third-party GitHub Actions by commit SHA, set `permissions: contents: read` by default, no secrets on pull-request runs from forks, and generate provenance attestations for release artifacts (upstream started doing this on November 25, 2026, commits `c301cd5cfe` and `a41c94c5a4` [V]). Publish SBOM (upstream has a CycloneDX template, commit `e9668c8`) [V].
6. **Release hygiene**: signed tags, reproducible build instructions, `cargo publish` only from CI.
7. **Advisory watch**: subscribe to GitHub security advisories for `google/brotli`, `dropbox/rust-brotli`, `dropbox/rust-brotli-decompressor`, `andybalholm/brotli`, and RustSec; a scheduled CI job runs `cargo audit` daily.
8. **Typosquatting and name confusion**: the package name `krapfli` should be reserved on crates.io early, and the README must state the canonical repository URL. [I]
9. **Fuzzing in CI**: requirement values (10 minutes per PR, 24 CPU hours per release). Add a corpus-integrity check so seeds cannot be silently deleted. Prepare OSS-Fuzz (`project.yaml` with sanitizers address, memory, undefined and `file_github_issue`), modeled on upstream's `projects/brotli`.

## 7. Concrete checklists

### 7.1 Error-handling design

- `DecodeError` is `#[non_exhaustive]`, implements `std::error::Error`, and is `Copy` or cheap to clone so it can be stored.
- A decoder that has returned `Err` enters a terminal `Failed(DecodeError)` state; every later call returns the **same** error (fixes the rust-brotli-decompressor #106 class). Enforce with a test that calls the API again after an error.
- `Step::NeedInput` carries a minimum byte count and is returned only from the bit reader at a slice boundary.
- Decoder loops use a `Fuel` counter; exhaustion returns `DecodeError::WorkLimit`.
- No `bool` returns from validators; use `Result<(), DecodeError>`.

### 7.2 Test plan (each item is a CI job or test target)

| ID | Test | Detects |
| --- | --- | --- |
| T1 | NBLTYPES equal to 1 in each category, then more than `1 << 24` symbols in that category in a metablock with insert length above remaining MLEN. Expect a typed error (the Rust port's equivalent of `FORMAT_BLOCK_SWITCH`) and bounded time. | Section 2.1 root cause. |
| T2 | Chunking differential: same stream fed whole, byte by byte, and random chunk sizes (if any streaming API exists). Identical result, or identical error kind. | Hidden state divergence between paths, the "safe versus unsafe" split. |
| T3 | Truncation at every offset; bit flips at every offset (bounded by size) for each conformance vector. No panic, bounded time and memory. | Panics, hangs. |
| T4 | Window cap: headers requesting WBITS 25 to 30 (large-window) and reserved values. Expect rejection by default and no allocation above the budget. | rustls and actix class. |
| T5 | Bomb corpus: zero-filled 1 GiB compressed, zero-bit-literal metablocks, 100000 empty metablocks, 100000 metadata blocks. Expect a limit error and flat memory. | CVE-2025-6176 class, CPU bombs. |
| T6 | Boundary integers: lengths 2^31 - 1, 2^31, 2^32 - 1, 2^32 in unit tests of size and position arithmetic, plus a generator-fed run beyond 4 GiB nightly; also an i686 or wasm32 build running the unit tests. | CVE-2020-8927 class, `usize` width bugs (rust-brotli #15, #42). |
| T7 | Lint canary (section 4.2) and a CI grep that fails on `debug_assert` in files that guard indices or sizes, `as ` casts (outside an allowlist), `.unwrap()`, `unsafe`. | Lint drift, debug-only guards. |
| T8 | Reference differential, in a separate process: every krapfli output decodes under the pinned upstream decoder; every `--recompress` input is accepted or rejected identically by krapfli and upstream (or krapfli is stricter); decompressed bytes equal. | Invalid streams, leniency bugs. |
| T9 | Adversarial search inputs (section 4.1) with wall-clock and memory assertions. | Pathological time. |
| T10 | Stack test at 128 KiB thread stack. | Recursion. |
| T11 | CLI tests (section 5): same file, symlink, hard link, FIFO, `/dev/zero`, escape-sequence file names, injected failure during rename. | File-handling class. |
| T12 | Panic containment: panic injection in a worker; process still emits a valid best candidate or a clean error code. | Section 4.2. |
| T13 | Sticky error: call after error returns the same error. | rust-brotli-decompressor #106 class. |
| T14 | Fuzz targets with `-Zsanitizer`-free pure Rust (no unsafe) plus the C baseline boundary under ASan and UBSan. | General. |

### 7.3 Suggested workspace lint block

```toml
[workspace.lints.rust]
unsafe_code = "forbid"
unused_must_use = "deny"
missing_docs = "deny"
unreachable_pub = "deny"
rust_2018_idioms = { level = "deny", priority = -1 }

[workspace.lints.clippy]
all = { level = "deny", priority = -1 }
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
expect_used = "deny"
panic = "deny"
unreachable = "deny"
todo = "deny"
unimplemented = "deny"
indexing_slicing = "deny"
arithmetic_side_effects = "deny"
integer_division = "deny"
cast_possible_truncation = "deny"
cast_sign_loss = "deny"
cast_possible_wrap = "deny"
as_conversions = "deny"
let_underscore_must_use = "deny"
string_slice = "deny"
unwrap_in_result = "deny"
panic_in_result_fn = "deny"
print_stdout = "deny"
print_stderr = "deny"
exit = "deny"
mem_forget = "deny"
dbg_macro = "deny"
large_stack_arrays = "deny"
large_stack_frames = "deny"
disallowed_methods = "deny"
missing_panics_doc = "deny"

[profile.release]
overflow-checks = true
panic = "unwind"
```

The lint names in the clippy table other than `all`, `pedantic`, and `disallowed_methods` were accepted by clippy 1.100.1 in my local test crate [V]. Using `exit`, `print_*`, and `as_conversions` as hard denies will need narrowly scoped `#[allow(..., reason = "...")]` at the single CLI output layer and in any integer conversion helper module; the requirement already demands that every `#[allow]` carry a reason. Suggested `clippy.toml` `disallowed-methods` entries (from the gap test): `slice::copy_from_slice`, `slice::split_at`, `Vec::insert`, `Vec::drain`, `slice::chunks`, `Vec::with_capacity`, `Vec::swap_remove`, `Vec::remove`, `slice::clone_from_slice`, `str::from_utf8_unchecked`, with checked or fallible replacements provided by one small, heavily tested helper module. I have not verified the exact path spellings accepted by `disallowed-methods` for each entry; verify with the canary job.

## 8. Open items and unverified claims

- [U] Exact reachable trigger bytes for CVE-2026-111497, and whether the unsafe-path behavior is a hang. I did not build v1.2.0 or craft a stream.
- [U] Whether the OOB write in the C decoder is exploitable on stock builds beyond what the secondary sources claim.
- [U] Historical OSS-Fuzz findings for brotli (tracker not scriptable from here).
- [U] When the Rust decoder first rejected single-block-type switches (shallow clone).
- [U] Whether issue #1565's 32-bit overflow in the quality 11 path is reachable (the report is "exec-blocked" and was closed as not planned).
- [U] Whether upstream's CLI refuses to write binary data to a terminal.
- [U] Completeness of "no advisories" for JavaScript, C#, Java ports (package-name search only).
- [I] Claims about overcommit, default thread stack sizes, `panic = "abort"` consequences, and abort-on-allocation-failure come from general knowledge of the Rust standard library and operating systems, not from experiments here; confirm with the pinned toolchain before relying on them.
- Dates: GitHub listed CVE-2026-111497 as published October 22, 2026. CWE-787 appears in secondary sources only.

## 9. Source index

Advisories and databases:

- https://github.com/advisories/GHSA-9v8h-qqgm-4m35 (CVE-2026-111497)
- https://github.com/advisories/GHSA-2qfp-q593-8484 and https://services.nvd.nist.gov/rest/json/cves/2.0?cveId=CVE-2025-6176
- https://github.com/advisories/GHSA-5v8v-66v8-mwm7 and https://services.nvd.nist.gov/rest/json/cves/2.0?cveId=CVE-2020-8927
- https://github.com/andybalholm/brotli/security/advisories/GHSA-c9gr-gmg4-2vqv
- https://rustsec.org/advisories/RUSTSEC-2021-0131.html, https://rustsec.org/advisories/RUSTSEC-2021-0132.html, https://rustsec.org/advisories/RUSTSEC-2026-0448.html, https://rustsec.org/advisories/RUSTSEC-2026-0455.html, https://rustsec.org/advisories/RUSTSEC-2026-0348.html (from https://github.com/RustSec/advisory-db)

Commits and tags in https://github.com/google/brotli:

- `0ed4268a4401abcb4472096340477cf4af7d1a2b`, `50a9b70a4d5e1443fc40927952276b68fffa83a0`, `b418fa81c48262a86a95332b0bc6d62c30aa78b6`, `da9806362874b9bd4b552a3af360b5d6347beb12` (CVE-2026-111497)
- `223d80cfbec8fd346e32906c732c8ede21f0cea6` (CVE-2020-8927)
- `67d78bc41db1a0d03f2e763497748f2f69946627` (PR #1234, CVE-2025-6176 Python output limit)
- `90f359c83bedc63f7d6c60a7dea415aa210ac299` (PR #1538), `037b70e2ad03` (base64 mode), `0ff60731f803851cfd816205b32bb1dc6657c3b0` (SECURITY.md)
- Tags v1.0.10, v1.1.1, v1.2.0, v1.2.1; master at `717514a67b3f8abf53365d4471a102a60fff8ef5`
- Issues #1331, #1508, #1509, #1546, #1565, #1606, #986; PR #1611

Rust implementations:

- https://github.com/dropbox/rust-brotli-decompressor (commit `e41b4179f5c500f1d7d4df8c38ac8d6d616fab4e`; commit `4214f8e272fdf9a4127b8b877ae3a59193116206`; issues #13, #21, #24, #106)
- https://github.com/dropbox/rust-brotli (commit `bd4a1b65d7c3c40bbb681989194598ae989ad8ce`; issues #15, #42, #53, #217, #245 to #249, #257, #258, #272, #280)

Writeups (secondary):

- https://nodejs.org/en/blog/vulnerability/october-2026-security-releases
- https://broccoli2shell.com
- https://ellio.tech/en/blog/node2shell-cve-2026-111497-rce-on-stock-nodejs-builds
- https://www.aikido.dev/blog/node2shell-nodejs-brotli-rce-cve-2026-111497
- https://opensourcemalware.com/blog/node2shell-affects-python
- oss-security thread, https://www.openwall.com/lists/oss-security/2026/10/23/25 (notes the problem reaches all consumers, for example Envoy)

Standards:

- https://www.rfc-editor.org/rfc/rfc7932 (meta-block size limit, WBITS 10 to 24, block-switch rules)

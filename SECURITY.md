# Security policy

krapfli is an ultra-high-effort Brotli encoder written in Rust, with a decoder used for round-trip verification and for the `--recompress` mode. Security is a design goal, not a later hardening pass. This document gives the threat model, the security properties we aim to provide, and how to report a vulnerability.

The background research behind these rules, with sources, is in [docs/development/SECURITY_ANALYSIS.md](docs/development/SECURITY_ANALYSIS.md).

## Reporting a vulnerability

Please do not open a public issue for a suspected vulnerability.

Report it privately through GitHub: open https://github.com/ymeadows/krapfli/security/advisories/new (the "Report a vulnerability" button on the repository's Security tab). The report is visible only to the maintainers and to you.

Please include:

- The krapfli version or commit, the Rust toolchain, and the operating system and architecture.
- The exact command line, options, and limits used (`--memory-limit`, `--time-limit`, and so on).
- A minimal input that triggers the problem (for a compressed input, the `.br` file; please compress or encrypt samples that could be harmful to open).
- What you observed (panic message, crash, hang, memory growth, invalid output) and what you expected.
- Whether the input reaches the encoder, the recompression decoder, the verification decoder, the CLI layer, or the optional C baseline component.
- Whether you believe the issue also affects another Brotli implementation. If it does, tell us whether you have notified that project, and we will coordinate.

Our response targets. These are targets that the maintainers aim for, not a guaranteed service level:

| Step | Target |
| --- | --- |
| Acknowledge receipt | Within 5 business days |
| Initial assessment and severity | Within 10 business days |
| Fix or mitigation plan communicated to the reporter | Within 30 days of the assessment for high severity |
| Public disclosure | Coordinated with the reporter; default is within 90 days of the report, sooner when a fix is released, later only by agreement for complex issues |

We will credit reporters in the advisory unless they ask us not to. We will request a CVE identifier through GitHub Security Advisories for confirmed vulnerabilities with security impact (see the severity table). We do not currently offer a bounty.

Good-faith research is welcome. Do not access data that is not yours, do not degrade services of others, and test only against your own copies of krapfli. We will not pursue action against researchers who follow this policy and report promptly.

If the issue is in an upstream project (Google Brotli, `brotli-decompressor`, `rust-brotli`, or another dependency), report it to that project as well. Google's intake for Brotli is https://g.co/vulnz according to the upstream `SECURITY.md`.

## Supported versions

Until a stable 1.0 release exists, only the latest tagged release and the default branch receive security fixes. After 1.0 this section will name the supported release lines. Security fixes are released as patch versions and recorded in `CHANGELOG.md` under a SECURITY heading, using plain language (no vague commit messages). A fix to the optional C baseline component bumps the pinned upstream commit and says so explicitly.

## What krapfli is, and what it processes

Assets worth protecting, in order:

1. Integrity of the user's files: never overwrite input, never emit a stream that is not valid RFC 7932 Brotli, never emit a stream that does not decode to the exact input bytes.
2. Availability of the machine running krapfli (CPU, memory, disk, process lifetime), including shared CI runners and build servers.
3. Confidentiality and integrity of the host: no code execution, no memory disclosure, no writes outside the intended output.
4. Integrity of the supply chain: source, dependencies, release artifacts.

## Trust boundaries and attacker model

All of the following are treated as attacker-controlled:

| Input | How an attacker supplies it |
| --- | --- |
| The file to compress | Build pipelines that compress untrusted or third-party assets, user uploads, package contents. |
| A `.br` stream passed to `--recompress` | A downloaded asset, a cached CDN object, an artifact from another build. |
| File names, directory contents, symlinks, and special files | An extracted archive or a shared working directory. |
| Size hints and file metadata | `stat` results, `Content-Length` values supplied by a calling tool, a file that grows while being read. |
| Command-line arguments and environment | Wrapper scripts that interpolate untrusted strings. |
| The output directory | A directory that another local user can write to (for example a shared temp directory). |

We assume the attacker can run arbitrary code on the same machine as krapfli only in the supply-chain and local-filesystem cases below, and cannot otherwise execute code on the host.

Out of scope as security vulnerabilities (they are still welcome as normal bug reports):

- Compressed output that is valid but larger than another encoder's output.
- Slowness within the documented effort, time, and memory limits. Exceeding the configured limits is in scope.
- Attacks that require an attacker who can already modify krapfli's binary, its dependencies' source, or the user's shell environment.
- Behavior of other Brotli decoders (browsers, CDNs, Node.js) on valid streams, unless krapfli produces a stream that is invalid or near the format's resource extremes that decoders are known to limit (see "Decoder cost guard" below).

## Security properties we aim to provide

These are goals backed by enforced rules and tests, not guarantees. Each is derived from a specific incident in the Brotli ecosystem, documented in docs/development/SECURITY_ANALYSIS.md.

Memory safety and control flow

- All krapfli crates carry `#![forbid(unsafe_code)]`. There are two exceptions, each a dedicated crate that the default CLI build does not contain. The first is `krapfli-cref`, which calls the unmodified Google C encoder through a thin FFI wrapper (`crates/krapfli-cref/src/ffi.rs`). It never links the C decoder. The seeds come from `krapfli-seed`, a safe Rust encoder with byte-identical output, and `krapfli-cref` is used by tests, fuzzing, and benchmarks as the oracle, and by the CLI only when built with the `cref` feature. The second is `krapfli-ffi`, the C interface: a C caller passes raw pointers, and `crates/krapfli-ffi/src/abi.rs` checks them for null and turns them into slices. Everything else in that crate is safe Rust. Passing a pointer or a size that is not valid is a bug in the caller, as with any C library, and out of scope for this policy.
- `krapfli-seed` is adopted code (from mbrotli, MIT). It forbids `unsafe` and, since December 16, 2026, is held to the same lint table as the other crates (a few local exceptions carry a reason; see its `PROVENANCE.md`). Where the original code would have panicked, it now does the nearest harmless thing and keeps going, so a defect there would produce a wrong stream, not a panic and not memory corruption. krapfli decodes every candidate stream and compares it with the input before using it, so a wrong seed stream is rejected. Its review is `docs/development/SEED_ENCODER_AUDIT.md`. A panic or a wrong accepted stream from it on any input is a bug in scope for this policy.
- No panic on any input in library code. Panics are treated as bugs. At the process boundary, a panic in a search worker is caught when the worker thread is joined and turned into an error (`EncodeError::Worker`, see `crates/krapfli-encoder/src/pipeline/workers.rs`). The affected run fails and no output is written; krapfli does not return a partial or best-so-far result after a worker panic. No panic unwinds across an FFI boundary: `krapfli-ffi` catches it and returns `KRAPFLI_FAILED`.
- No discarded `Result`. Errors are typed. A decoder that has failed stays failed and keeps reporting the same error.
- Status values that mean different things are different types. "Need more input" and "invalid stream" are never the same value. (This is the root cause class of CVE-2026-111497.)

Arithmetic

- Release builds use `overflow-checks = true`. Bare `as` casts and unchecked arithmetic are lint errors. Sizes, offsets, and lengths above 2 GiB and 4 GiB are covered by tests.

Resource limits

- Every decoder run (recompression input and verification of our own output) enforces an explicit maximum output size, a work budget, a window size limit, and a memory budget, and rejects streams that exceed them. Verification of our own output allows at most the original input length.
- Default limits (the same numbers as in the README Limitations section): the CLI refuses an input file or standard input larger than 1 GiB (`input_too_large`), and with `--recompress` it refuses a Brotli stream whose decoded output would exceed 1 GiB (reported as an invalid or oversized stream). The constant is `Limits::DEFAULT_MAX_OUTPUT` (`1 << 30`), applied as `read_cap` and `output_cap` in `crates/krapfli-cli/src/batch/job.rs`. `--memory-limit` lowers the input cap to that value (if smaller than 1 GiB) and the decoded-output cap to one 64th of it; it never raises either above 1 GiB. The decoder memory budget defaults to 4 GiB (`Limits::DEFAULT_MAX_MEMORY`).
- Without `--memory-limit` there is no overall memory cap for a whole run. The 1 GiB input and output caps bound the data, but the encoder's working set is many times larger than the input.
- Large-window (non-standard) Brotli streams are rejected by default.
- Allocations sized from untrusted data use fallible allocation under the configured memory limit.
- With `--memory-limit`, every structure whose size depends on the input (the data, the seed encoders, match tables and finders, parse graphs, and the entropy and structure stages) is charged against the limit before it is allocated. What does not fit is reduced or skipped, and an input whose stock seed does not fit is refused. The estimates leave out allocator overhead and freed memory the system allocator keeps; `docs/CLI.md` gives the measured slack.
- Search loops terminate within the configured iteration, time, and memory budgets, and retain the best validated candidate while they run. (A worker panic is the exception: see above.)

Output correctness

- Every candidate stream is decoded by a decoder that shares no code with the encoder and compared byte for byte with the input before it is retained or written.
- CI additionally decodes outputs with the pinned upstream reference decoder in a separate process. The reference decoder is never linked into released artifacts.

File handling

- The input is never overwritten. Output is written to a temporary file in the destination directory and renamed into place. An output that is any input of the run (by device and inode, including through links) is refused.
- With `--recursive`, every directory is opened relative to its parent and every file relative to its directory without following symbolic links, each is checked against the device and inode the walk saw, and the output is created and committed in the same open directory. A file or directory swapped during a run (for example for a symbolic link) makes that file fail; it never redirects a read or a write outside the tree. This holds on Unix; other platforms use path-based checks.
- Untrusted bytes (file names, error text derived from stream contents) are escaped before being printed, so they cannot inject terminal control sequences. Stream contents are never echoed.
- Special and unbounded inputs (for example `/dev/zero`) are subject to a maximum input size.

Decoder cost guard

- krapfli output stays within conservative bounds for window size, metablock count, and block-type counts, so that assets we produce do not push downstream decoders toward format extremes that other implementations have limited.

## Known non-guarantees

We want these to be explicit.

- Memory safety of Rust code does not prevent denial of service. A panic, a stack overflow, an out-of-memory condition, or a very long search is still an availability problem, and we treat them as vulnerabilities when an attacker can trigger them within the configured limits.
- Allocation limits are budgets krapfli enforces. We do not rely on allocation failure, because operating systems may overcommit memory.
- Determinism holds for a fixed seed and a fixed deterministic budget (iteration counts). Wall-clock time limits make the amount of work, and therefore the output, depend on machine speed.
- The optional C baseline component processes untrusted input in C. A vulnerability there is in scope for krapfli's advisory process when the CLI is built with the `cref` feature, which links it statically into the krapfli process, with no separate process and no resource limits of its own. We mitigate it by pinning and hash-verifying the vendored source and by validating every candidate with the independent decoder before it is written. The default build does not contain it (the `seed` feature uses `krapfli-seed` instead), and `--no-default-features` removes both. Upstream encoder bugs may not be fixable by us, and we will track and report them upstream; because `krapfli-seed` reproduces the C encoder's output, a logic fix upstream that changes output must be ported to it as well.
- Supply-chain controls reduce but do not eliminate risk from dependencies.

## Severity guidance

We use CVSS as a guide and these practical categories.

| Severity | Examples |
| --- | --- |
| Critical | Code execution or memory corruption in any krapfli crate or in the C baseline component, reachable from untrusted input. Overwriting or corrupting a file outside the intended output. |
| High | Remote-triggerable crash, hang, or unbounded memory use within configured limits. Output that is silently not equal to the input (data corruption) or an invalid stream reported as success. Decoder accepting a stream the reference decoder rejects, where the result is used as trusted. |
| Medium | Terminal escape injection, temp-file or symlink handling flaws without data loss, limit bypass that needs unusual settings. |
| Low | Information leaks of paths or versions, minor limit inaccuracies, documentation errors with security impact. |

Any panic reachable from untrusted input within the configured limits is at least Medium, because the project requires zero panics.

## Our development practices (summary)

- Fuzzing with separate targets for the encoder, the recompression decoder, and the CLI argument and I/O layer. Pull requests run a 60 second smoke run per target (`.github/workflows/ci.yml`); `.github/workflows/extended.yml` runs longer sessions when started by hand. Any panic, hang, or out-of-memory result is a failure. There is no continuous fuzzing service and no OSS-Fuzz integration yet.
- Strict lints in CI: denied `unwrap`, `expect`, `panic`, `indexing_slicing`, unchecked arithmetic, and truncating casts, plus a canary job that confirms the lints still fire.
- Dependency policy: minimal dependencies, pinned and committed `Cargo.lock`, `cargo deny` and `cargo audit` in CI (`deny.toml`, `scripts/check.sh`), no build scripts or procedural macros that download or execute external content, and review of every dependency feature that enables `unsafe` code.
- GitHub Actions are pinned by commit hash and run with minimal permissions. Release archives are published with SHA-256 checksum files (`.github/workflows/release.yml`).
- `cargo vet` runs on every pull request against the records in `supply-chain/`. As of December 13, 2026, 9 of the 26 third-party crates are covered by audits imported from Mozilla, Google, the Bytecode Alliance, Embark Studios, ISRG, and Zcash, and 17 are exempted without an audit of our own (they are listed in `supply-chain/config.toml`).
- A gitleaks scan of the full git history runs on every pull request, and every source file carries an SPDX license line that the gate checks.
- The CI workflows are audited by zizmor on every pull request. Actions are pinned by commit, the workflow token is read-only, pull request workflows have no access to secrets, and a workflow from an outside contributor runs only after a maintainer approves it.
- Not yet done: release provenance attestations, a software bill of materials, and an OSS-Fuzz integration. These are planned, not in place.
- We watch advisories for `google/brotli`, `dropbox/rust-brotli`, `dropbox/rust-brotli-decompressor`, `andybalholm/brotli`, and RustSec, and review upstream correctness commits that touch the pinned C encoder, because security fixes can land under neutral commit messages.

## Hardening advice for users

- Run krapfli with explicit limits: `--memory-limit`, `--time-limit`, and a maximum input size, especially on shared or CI machines.
- When processing untrusted trees, run krapfli as an unprivileged user in a scratch directory, and do not point it at world-writable output directories.
- For `--recompress`, treat the input `.br` file as untrusted. Keep the default output cap, or lower it.
- Do not parse krapfli's human-readable output in scripts. Use the machine-readable statistics.
- Keep decoders in your serving path (Node.js, libbrotli, and others) up to date. CVE-2026-111497 affected the C decoder in widely deployed products, and compressed input from any source should be treated as hostile.

## Disclosure of past issues

None yet. Resolved advisories will be listed here with their identifiers.

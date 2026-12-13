# krapfli verification status

Status as of December 12, 2026. This document covers requirement 8.1
(formal verification with Anneal and Lean 4). Section 12 is the current
status table for the verified building blocks in `crates/krapfli-verified`,
and section 13 lists the `crates/krapfli` call sites that now run that
verified code; sections 5 to 9 record the earlier feasibility spike in
`verification/spike`.

## 1. Summary

- **Current status (section 12):** in `crates/krapfli-verified`, three
  functions are verified by Anneal at the functional level against the
  compiled Rust, with overflow checks on: `distance::update_cache` and
  `distance::resolve_short_code` (RFC 7932 section 4 distance cache) and
  `bits::peek_bits`. The bit writer and reader (`write_bits`, `refill_byte`,
  `consume_bits`), `kraft_sum`/`is_complete_code`, `literal_context_id`, and
  the insert/copy/block-count code tables are proven only as plain Lean 4
  models (not linked to the Rust code) and are tested against krapfli.
  `verification/anneal/run-in-docker.sh verify-all` re-checks everything.
  Since December 12, 2026 `crates/krapfli` depends on `krapfli-verified` and
  calls all three Anneal-verified functions on the decode path, plus most of
  the Lean-modeled ones (section 13).

- **Anneal works for krapfli, but not natively on macOS.** On this Apple
  Silicon Mac it runs only inside a native arm64 Linux container, using an
  Anneal toolchain built from source with a small patch to Anneal's Nix
  flake (section 3). CI on x86_64 Linux can use the published toolchain
  directly.
- **One functional property is verified end to end by Anneal** (no `sorry`,
  no added axioms, kernel replay passed, untainted receipt):
  `kraft_contribution(len: u32) -> u32`, compiled with
  `-Coverflow-checks=yes`, returns normally for every `u32` input (so no
  overflow or shift check can fire) and returns exactly
  `if len = 0 ∨ 15 < len then 0 else 2^(15 - len)`.
- **A second, weaker result is verified automatically:** `log2_floor_nonzero`
  is free of undefined behavior (Profile v1 baseline safety), proven by
  Anneal's `AutoProve` with a one-line proof. Anneal flags its specification
  as trivial, correctly.
- **Capture accepts all four spike functions**, including a slice loop with
  `checked_add` and a bit writer that pushes to a `Vec<u8>` through `&mut`.
  Proofs for the looping functions were not attempted in the spike.
- **Plain Lean 4 model proofs** (not linked to the Rust code) cover
  `log2` correctness for all 32-bit inputs and the bit writer's
  value-preservation lemmas.
- **Cost:** a 6-line Rust function needed about 270 lines of Lean (spec,
  helper lemmas, proof). Verification takes 30 to 45 seconds per function.

## 2. Tool versions and pins

| Component | Version | Notes |
| :--- | :--- | :--- |
| google/anneal | commit `dbba5c884b1959f3312962075b0b99dc74581723` (main, 12/11/2026) | Latest tag is `anneal-v0.2.0-alpha.18`. Source build reports `cargo-anneal 0.0.0-dev`. |
| cargo-anneal (crates.io) | `0.2.0-alpha.18` | Installs on macOS but `setup` refuses (section 3). Its pinned archive is x86_64 Linux only. |
| Lean (inside the Anneal toolchain) | `leanprover/lean4:v4.35.0` (commit `eb6cafb7`) | Pinned by Anneal (`trusted/lean/lean-toolchain`). |
| rustc used by capture | `1.98.0-nightly (f8a08b688 2026-05-30)` | Pinned by Anneal's flake (`rustDate = "2026-05-31"`). |
| Capture target | `x86_64-unknown-linux-gnu` | The only target Anneal's capture admits. |
| elan (host, for plain Lean) | `4.5.0` | Default toolchain `leanprover/lean4:v4.35.0`. |
| Nix (host) | Determinate Nix 3.24.5 (nix 2.35.6) | Container builds use the `nixos/nix:latest` image (nix 2.36.0). |
| Docker Desktop | 29.10.1, QEMU backend, 7.7 GiB VM memory | Rosetta emulation is not enabled. |
| Host Rust | rustc 1.100.1 (Homebrew), rustup stable | Only for `cargo test` of the spike crate. |

Install commands actually used:

```sh
# Anneal source (pinned)
git clone https://github.com/google/anneal
git -C anneal checkout dbba5c884b1959f3312962075b0b99dc74581723

# Plain Lean on the host
curl -sSfL https://raw.githubusercontent.com/leanprover/elan/master/elan-init.sh -o elan-init.sh
sh elan-init.sh -y --default-toolchain leanprover/lean4:v4.35.0

# Published alpha (fails on macOS, see section 3)
cargo install --locked cargo-anneal@0.2.0-alpha.18
cargo anneal setup

# What works on this Mac: build and run in arm64 Linux containers
verification/anneal/run-in-docker.sh build-toolchain
verification/anneal/run-in-docker.sh verify verification/spike/proofs/kraft_contribution
```

## 3. Platform findings (verbatim errors)

Anneal's alpha documentation says it "verifies only a small, pointer-free
scalar subset of Rust ... (`x86_64-unknown-linux-gnu` Profile v1)" and that
the developer alpha "checks selected Rust functions or scalar crates on
x86-64 Linux with glibc". On this machine:

1. **Published alpha on macOS.** `cargo anneal setup` prints:
   `error: the downloadable alpha toolchain requires x86-64 Linux with glibc`
2. **Toolchain built natively for aarch64-darwin with Nix.** The flake
   lists `aarch64-darwin`, but the build fails linking the capture driver:
   `ld: library not found for -lz`. After adding zlib, a capture unit test
   fails on macOS (`assertion failed: shared.canonicalize(&base.join("real/top.rs/")).is_err()`).
   With tests skipped the archive builds and `setup` succeeds, but
   verification fails at capture:
   `invalid Rust sysroot layout at .../toolchain/<hash>/rust`.
   The source shows why this cannot be patched without touching Anneal's
   trusted computing base: on non-Linux hosts capture returns
   `typed MIR capture requires Linux to authenticate the loaded rustc driver`.
3. **x86_64 Linux container under Docker Desktop's QEMU emulation.**
   rustc itself crashes:
   `process didn't exit successfully: .../rustc -vV (signal: 11, SIGSEGV: invalid memory reference)`
   and `qemu: uncaught target signal 11 (Segmentation fault) - core dumped`.
   Enabling Docker Desktop's Rosetta emulation would likely fix this but
   changes a machine-wide setting, so it was not tried.
4. **aarch64 Linux (native arm64 container).** Upstream's aarch64-linux
   path is not exercised either. Three build problems needed a patch
   (`verification/anneal/flake-aarch64-linux.patch`):
   - `-C linker-features=-lld is unstable on the aarch64-unknown-linux-gnu target`
     (the build wrapper passes an x86-only flag);
   - capture's own tests fail with
     `unsupported target TargetTuple("aarch64-unknown-linux-gnu") during capture`,
     because capture only admits the x86_64 Linux target, so the toolchain
     needs the x86_64 Linux `rust-std` to cross-capture;
   - the packer rejects that extra `rust-std` until its sanitizer runtimes
     are removed (`excluded payload ... leaked into archive`).
   The patched archive also cannot run inside the `nixos/nix` image (the
   packed binaries use the FHS loader `/lib/ld-linux-aarch64.so.1`), so
   verification runs in an `ubuntu:24.04` arm64 container with
   `--privileged` so that Anneal's bubblewrap sandbox starts. Receipts
   record `"elaboration_sandbox": "linux_bwrap"`.

The patch only changes how the toolchain is built and packaged (build
flags, an added standard library, skipped capture self-tests on darwin and
aarch64). It does not change `trusted/` sources. It does mean our host
toolchain is not the one Anneal qualifies for release, which is an
additional trust caveat for local runs. **CI should run on x86_64 Linux
with the published toolchain of a pinned release**, where none of this
applies, and local arm64 runs should be treated as a developer convenience.

## 4. How to run

```sh
# Once (about 5 minutes; downloads about 3 GB): build the patched toolchain
verification/anneal/run-in-docker.sh build-toolchain

# Re-check every proof: Anneal on each verification/proofs/*/request.json
# (writing receipt.json and timing.json next to it) and the pinned Lean on each
# verification/proofs/*/Model.lean. Exits nonzero if anything fails.
ANNEAL_WORK=$HOME/.cache/krapfli-anneal ANNEAL_CPUS=3 \
  verification/anneal/run-in-docker.sh verify-all

# Check one plain Lean model with the pinned Lean (fails on sorry or new axioms)
verification/anneal/run-in-docker.sh check-model verification/proofs/kraft_sum/Model.lean

# Verify a unit and write its receipt next to the proof
verification/anneal/run-in-docker.sh verify verification/proofs/update_cache
verification/anneal/run-in-docker.sh verify verification/spike/proofs/kraft_contribution
verification/anneal/run-in-docker.sh verify verification/spike/proofs/log2_autoprove

# Fast proof iteration (elaboration only, no kernel replay, no receipt, exit 3)
verification/anneal/run-in-docker.sh verify verification/spike/proofs/kraft_contribution --fast-check

# Plain Lean model proofs (host, no container)
lean verification/spike/lean-model/SpikeModel.lean

# Rust unit tests of the spike crate
cargo test --manifest-path verification/spike/Cargo.toml
```

`ANNEAL_WORK` must point at the directory that holds
`omnibus-aarch64-linux.tar.zst` from `build-toolchain` (default
`$HOME/.cache/krapfli-anneal`); it is only read when the container does not
exist yet. `ANNEAL_CPUS` (default 3) caps the CPUs of every container the
script starts. A proof directory may contain an `anneal.args` file with extra
`cargo anneal verify` flags on one line; `resolve_short_code` uses it for
`--lean-memory-mb 6144`. `verify-all` took 2 minutes 45 seconds on December
12, 2026 (three Anneal units at about 55 seconds each, four models in about 5
seconds).

The first `verify` call creates a container (`krapfli-anneal-verify`),
installs Rust, builds `cargo-anneal` from the pinned commit, and runs
`cargo anneal setup --local-archive`. That takes about 2 minutes; later
calls reuse it. Remove it with `docker rm -f krapfli-anneal-verify`.

On x86_64 Linux CI, the equivalent is:

```sh
cargo install --locked cargo-anneal@<pinned version>
cargo anneal setup --clear-old </dev/null
cargo anneal verify --request verification/spike/proofs/kraft_contribution/request.json \
  --receipt-out receipt.json
```

Exit codes: `0` verified, `1` verification failure, `2` tool or argument
error, `3` `--fast-check` passed (never a pass for CI).

## 5. What the spike proved

Spike crate: `verification/spike/` (its own workspace root,
`#![forbid(unsafe_code)]`, `#![no_std]` plus `alloc`, no dependencies).

| Function | What it is | Anneal capture | Anneal proof | Plain Lean model |
| :--- | :--- | :--- | :--- | :--- |
| `kraft_contribution(len: u32) -> u32` | One code length's share of the Kraft sum, scaled by `2^15` | Profile v2 (with overflow checks) | **Verified: functional correctness + panic freedom for all inputs** | Proven |
| `log2_floor_nonzero(x: u32) -> u32` | Branch-only binary search | Profile v1 | **Verified: UB freedom only** (AutoProve) | Proven: `2^r ≤ x < 2^(r+1)` for `0 < x < 2^32` |
| `kraft_sum(&[u8]) -> Option<u32>` | Kraft sum over a slice with a `while` loop and `checked_add` | Profile v2, admitted | Not attempted | Not modeled |
| `write_bits(&mut BitWriter, u32, u64) -> bool` | Append up to 56 bits to a `u64` accumulator, flush bytes to `Vec<u8>` | Profile v2, admitted | Not attempted | Proven: each flush and each append preserves the stream value |

Whole-crate scope (`{"kind": "crate"}`) also captures successfully.

### 5.1 `kraft_contribution`: the verified claim

Files: `verification/spike/proofs/kraft_contribution/`
(`request.json`, `Spec.lean` (44 lines), `StepLemmas.lean` (77),
`Proof.lean` (152), `receipt.json`, `timing.json`).

The specification (the human review surface) states, for the captured
program with `overflowChecks = true` and body identity
`rust-path-v1::kraft_contribution`: for every query whose arguments are
valid entry arguments, execution does not diverge, and the argument list
is a single scalar `x` for which execution returns normally with
`.scalar ⟨.i32, false, BitVec.ofNat 128 (kraftNat x.bits.toNat)⟩`, where

```lean
def kraftNat (len : Nat) : Nat :=
  if len = 0 ∨ 15 < len then 0 else 2 ^ (15 - len)
```

Because the body is captured with overflow checks and `panic = unwind`, a
failing `Assert` (the `15 - len` subtraction or the `<<` shift-amount
check) would fault rather than return, so a normal return for every input
proves that neither check can fire.

Proof technique: symbolic stepping through the MIR for the two
comparisons on the symbolic argument, then a case split. For `len > 15`
the rest of the run is closed by kernel evaluation. For `len ≤ 15` the
argument is one of 16 literals and each whole run is evaluated by the
kernel (`⟨40, rfl⟩`). This trick does not scale to wide inputs, but it is
a useful pattern for small domains such as code lengths.

Negative control: changing the Rust guard from `len > MAX_CODE_LENGTH` to
`len > 16` (so `15 - 16` would underflow) makes the same proof fail with
`proof_failed`, exit 1.

Receipt excerpt (`receipt.json`, Receipt Schema v3):

```json
{
  "status": "selected_unit_verified",
  "taint_reasons": [],
  "elaboration_sandbox": "linux_bwrap",
  "scope": { "kind": "selected_unit", "roots": ["kraft_contribution"] },
  "configuration": {
    "crate_name": "krapfli_spike", "edition": "2021", "opt_level": 0,
    "overflow_checks": true, "debug_assertions": false, "panic": "unwind",
    "target": "x86_64-unknown-linux-gnu", "pointer_bits": 64,
    "endian": "little", "mir_preserve_ub": true
  },
  "assumptions": [
    "faithful pinned compiler capture",
    "experimental Profile v2 MIR semantics: ... (long; see receipt)",
    "Lean kernel and admitted foundation",
    "intact compiler and verification environment"
  ],
  "deferred": [
    "complete review-surface reporting",
    "source-to-deployed-binary correspondence"
  ],
  "audit": { "axioms": ["propext"] }
}
```

Human-readable verdict:

```
[SCOPED] VERIFIED (SELECTED UNIT ONLY -- 1/5 required crate bodies; 5 required items UNVERIFIED)  [STAGE 0 ALPHA -- EXPERIMENTAL]
  Theorem    : Proof.verify : Expected.claim (Trusted.MirSemantics.UnitTheoremV2)
  Containment: linux_bwrap (ExecSeal Tier 1)
  Axioms     : [propext] (4608 replayed kernel declarations, 0 sorry)
```

What this does **not** say: it does not cover the other crate bodies
(`[SCOPED]`, not `[OK]`); it is about the MIR captured at `opt-level=0`
for `x86_64-unknown-linux-gnu`, not about a deployed binary
("source-to-deployed-binary correspondence" is deferred); a build
without overflow checks is a different program (there `15 - len` would
wrap, and it would need its own proof); and Profile v2 semantics are
marked experimental and are not yet bridged to Anneal's reference
semantics (`correspondence_provenance` is inapplicable).

### 5.2 `log2_floor_nonzero`: automatic UB freedom

Files: `verification/spike/proofs/log2_autoprove/`. The proof is one call
to `AutoProve.bodyVerified_of_autoVerifyAcyclic rfl rfl rfl`. The receipt
status is `selected_unit_verified` with a `spec_warnings` entry
`[anti-vacuity: trivial_property]`, because the property is `True`. In
safe Rust without overflow checks this establishes little beyond what the
compiler already guarantees; its value is showing that acyclic scalar
safety proofs are free. The functional property (`2^r ≤ x < 2^(r+1)`) is
proven only in the plain Lean model (section 6).

### 5.3 Timing (Apple M-series, arm64 container, 10 CPUs, 7.7 GiB)

| Run | Wall time |
| :--- | :--- |
| Bundled `zero()` example | 12.8 s |
| `kraft_contribution` full verify (capture 0.7 s, elaboration 2 s, export and audit about 22 s, external kernel replay with `con-ron` about 7 s) | 40 to 42 s |
| `log2_autoprove` full verify | 29 s |
| `--fast-check` iteration | 7 to 10 s |
| Capture alone | under 1 s |

## 6. Plain Lean 4 model proofs

`verification/spike/lean-model/SpikeModel.lean` (158 lines, core Lean
only, no Mathlib) checks with `lean` 4.35.0. `#print axioms` shows only
`propext` and `Quot.sound`. It proves:

- `kraftContribution_spec` and `kraftContribution_le` (each contribution
  is at most `2^14`, so a `u32` Kraft sum of fewer than `2^18` symbols
  cannot overflow);
- `log2Floor_correct`: the five-step binary search used by the Rust code
  returns `r` with `2^r ≤ x < 2^(r+1)` for all `0 < x < 2^32`;
- `flush_val` and `append_val`: in a model of the bit writer, appending
  `bits` at position `8 * |out| + nAcc` and flushing a byte both preserve
  the little-endian stream value. These are the core lemmas for a
  bit-level round-trip proof.

These are models written by hand. They prove the algorithms, not the Rust
code. They become evidence about krapfli only when an Anneal proof refines
the Rust body to the model.

## 7. Anneal's capabilities and limits, as observed

### 7.1 How specs and proofs are written and laid out

- A verification unit is a directory with `request.json` (crate root,
  source files, edition, `overflow_checks`, scope, and the Lean modules),
  a `specification` module (`Spec.lean`), and one or more `proof` modules.
- Specifications are Lean propositions over Anneal's MIR semantics:
  `SpecsV2 := ⟨safetyPre, property⟩`, where `property` quantifies over
  `Query` (arguments plus caller memory) and uses `BehaviorV2`,
  `DivergesV2`, and `ValidEntryArgsV2`. Only `Trusted.*` and `Init.*` may
  be imported by specifications.
- Proofs import bundled libraries (`Anneal.MirWp.*`, `Anneal.LoopInv`,
  `Anneal.AiPcc.MirPcc`, `Anneal.BitVec`, `Anneal.LinearArith`) and prove
  `Expected.claim`, which Anneal generates from the captured program and
  the spec. The proof engineer must read `capture/Captured.lean` (the MIR as
  Lean data) to write a stepping proof: block numbers, local indices, and
  storage markers all appear in the proof.
- `tools/anneal-spec` can lower Rust-syntax contracts
  (`#[cfg_attr(anneal, anneal::spec(ensures(|ret| ...)))]`) to `Spec.lean`,
  but its profile v1 lowering rejects references, slices, and generics,
  which most krapfli code uses. It was read but not used in the spike.
- `sorry` is only accepted with `--allow-sorry-in-proof`, which taints the
  receipt and makes the human verdict `[TAINTED]`.

### 7.2 Rust subset (observed by capture probes)

| Construct | Result |
| :--- | :--- |
| `u8`..`u128`, `usize`, `bool`, `if`, `match` on integers, shifts, `+ - * / %` | Admitted (Profile v1 when no references, overflow checks off) |
| Overflow checks (`overflow_checks: true` in `request.json`) | Admitted; each check becomes an `Assert`, which selects Profile v2 |
| `while` loops with index arithmetic | Admitted |
| `&[u8]` slices, `xs[i]`, `xs.len()` | Admitted (Profile v2) |
| `checked_add`, `Option` construction and `match` | Admitted |
| `struct` with a `Vec<u8>` field passed as `&mut`, `Vec::push` | Admitted |
| Plain `panic!("literal")` | Admitted (must be proven unreachable, or allowed under `--panic abort`) |
| `for x in xs.iter()` | Refused: `unsupported type: core::slice::Iter<'{erased}, u8>` |
| Iterator adaptors with closures (`fold`) | Refused: `closure value escapes into a call of ... Iterator::fold` |
| Generic function calling a trait operator (`T: Add`) | Refused: `unsupported core/alloc call <u32 as core::ops::arith::Add>::add` |
| `u64::from(u8)` | Refused: `unsupported core/alloc call ... From<u8> for u64>::from` (use `as`) |
| `slice::get` | Refused: `unsupported core/alloc call core::slice::<impl [T]>::get` |
| Floating point (`as f64`) | Refused: `unsupported cast kind: IntToFloat` |
| `panic!` with formatting | Erased to an unsupported terminator; the proof must show it is unreachable |
| Dependencies, multi-target crates, `unsafe fn` calls, trait objects, unwinding cleanup | Refused per the alpha documentation (not probed) |

Documented but not probed: Profile v2 also models `Vec::{new,
with_capacity, len, push, reserve, resize, extend_from_slice}`, `Box`,
payload enums, `Result` and `?`, fixed arrays, `split_at`, range indexing,
`count_ones`/`leading_zeros`/`trailing_zeros`, `to_le_bytes`, `min`/`max`.
Out-of-memory is assumed never to happen.

### 7.3 Panics and overflow

- Default capture uses `-Coverflow-checks=no`: arithmetic wraps and the
  proof says nothing about debug builds. With `overflow_checks: true`, each
  check is an `Assert`; under `--panic unwind` a failing check is a fault,
  so a proof of normal return proves the check never fires.
- Under `--panic abort`, panics terminate as `.aborted`; proving panic
  freedom then requires an explicit `EffectMaskV2.noAbort` obligation.
- **krapfli should verify with `overflow_checks: true`** so that proofs
  also rule out wrapping bugs, and should state wrapping explicitly with
  `wrapping_*` where it is intended.

### 7.4 What breaks or hurts

- Platform support (section 3) is the largest practical problem.
- Proofs are low level. They name MIR blocks, locals, and storage slots;
  any change to the Rust body or the compiler pin can break them. Expect
  proof maintenance on every edit of a verified function.
- Kernel evaluation of concrete runs is fast, and symbolic arithmetic
  needs bridging lemmas (several useful ones live in unbundled modules
  such as `Anneal.Core.*`, which target crates cannot import).
- Loops need invariants (`Anneal.LoopInv`, or `AutoProve` cutpoints for
  Profile v1 only). `AutoProve` covers only Profile v1 acyclic or
  cutpoint-annotated scalar bodies without calls.
- `--manifest-path` and `--overflow-checks` cannot be combined with
  `--request`; put `overflow_checks` in `request.json` instead.
- Profile v2 results carry a long list of semantic assumptions (no
  aliasing model, valid entry references, no allocation failure).

## 8. Coding guidelines for verifiable krapfli code

These apply to the modules listed as proof targets (bit I/O, entropy
coding, serialization, command validation). Heuristic search code may
use idiomatic Rust as long as its output passes through a verified
checker.

1. **Separate a verifiable core crate** (`krapfli-core` or similar) with
   no dependencies, `#![forbid(unsafe_code)]`, `#![no_std]` plus `alloc`,
   a single library target, and no `build.rs`, proc macros, or
   `[profile]`/`[lints]` tables in its `Cargo.toml` (Anneal refuses
   these in manifest mode). Keep I/O, threading, CLI, and floating-point
   cost models outside it.
2. **Small, non-generic, free functions** over integers, `bool`, fixed
   arrays, slices, and plain structs. Monomorphic generics are possible
   only by listing instantiations in the request; prefer concrete types.
3. **No iterators or closures in verified code.** Write `while i < n`
   loops with explicit indices. No `for`, `.iter()`, `.map()`, `.fold()`.
4. **Use primitive operators and `as` casts**, not trait calls: no
   `From`/`Into`, no `T: Add`, no `slice::get` (check `i < len` and
   index). Use `checked_add` or explicit comparisons for fallible math.
5. **No panics on reachable paths.** Report errors with `bool`,
   `Option`, or `Result` return values. If an assertion is needed, use a
   plain `panic!("literal")` and prove it unreachable; never format in a
   panic in verified code.
6. **Overflow:** build and verify with overflow checks on; use
   `wrapping_*` only where wrapping is intended and documented.
7. **No floating point** in verified code (cost estimates belong in the
   unverified search layer).
8. **State invariants as data, not as hidden state:** pass writer and
   reader state as explicit structs (`acc`, `n_acc`, `out`) and document the
   invariant in the doc comment; check it at entry and return `false`
   on violation, as `write_bits` does. This makes the precondition part of
   the function rather than an assumption about callers.
9. **Prefer bounded, small-domain parameters** (code lengths 0 to 15,
   alphabet sizes, window bits 10 to 24) and keep them as separate small
   functions. Small domains allow proofs by exhaustive kernel evaluation,
   which the spike showed is cheap.
10. **Keep verified functions short and stable.** A proof names MIR
    blocks; refactor the Rust before writing the proof, then freeze it.
11. **Write a plain Lean model next to each verified function** (the
    mathematical meaning, as in `Spec.kraftNat`) and prove algorithmic
    facts about the model separately from the MIR refinement.
12. **Pin everything:** Anneal commit, toolchain archive digest, and
    `request.json` flags (`overflow_checks`, `edition`). Review any change
    to `Spec.lean` like a change to a public API.

## 9. Prioritized proof plan for section 8.1

Feasibility ratings are for the current alpha and are honest estimates
from this spike. "High" means demonstrated pattern, days of work;
"Medium" means feasible but requires loop invariants or memory reasoning
not yet exercised here, weeks; "Low" means research-level effort or
blocked on Anneal features; "Not feasible now" means it should be covered
by testing and fuzzing instead.

| # | Target (from 8.1) | Plan | Feasibility |
| :--- | :--- | :--- | :--- |
| 1a | No panics or overflow in bit writer scalar helpers (mask, shift, byte extraction) | Per-function Anneal proofs with overflow checks on, as for `kraft_contribution` | High |
| 1b | No panics or overflow in `write_bits` (with `Vec::push` and a flush loop) | Profile v2 proof with a loop invariant (`n_acc ≤ 7 + 56`, `acc < 2^n_acc`) and `Vec` reasoning; capture already accepts it | Medium |
| 1c | No panics in bit reader and all serialization code | Same pattern as 1b, function by function; requires that code to follow section 8 | Medium for each function, Low for "all serialization code" as a whole |
| 2 | Encode then decode returns the original, per bitstream element | Prove at model level in plain Lean first (started: `append_val`, `flush_val`); then refine each Rust encoder function to its model with Anneal | Model: High. Anneal refinement: Medium for fixed-width fields, Low for prefix codes and context maps |
| 3 | Prefix codes: Kraft equality, max length 15, canonical codes per RFC 7932 | Kraft per-symbol term: done. Kraft sum loop (`kraft_sum`) and max-length check: loop invariant proof. Length-limited Huffman construction: verify a checker on its output rather than the construction algorithm | Checker: Medium. Construction algorithm: Low |
| 4 | LZ77 command validity (window, lengths, distances; replay reproduces input) | Verify a command validator and a replay function; emit only validated commands. Replay equality needs `Vec` growth reasoning | Validator: Medium. Replay correctness: Low |
| 5 | Distance cache and context ID computations match an RFC 7932 Lean model | Small scalar or fixed-array functions, close to the `kraft_contribution` pattern | High to Medium |
| 6 | End-to-end `decode(encode(x)) = x` against a Lean RFC 7932 decoder | Stretch goal. Realistic scope: a Lean decoder model for one meta-block type plus model-level round-trip proofs; tie individual Rust serializers to the model via target 2. Full pipeline refinement is out of reach for this alpha | Low (model subset), Not feasible now (whole pipeline) |
| 7 | Termination and budget adherence of search loops | Termination of simple bounded loops is provable (Anneal proves `¬ DivergesV2`). Budget adherence of multithreaded heuristic search: Anneal has no concurrency model | Simple loops: Medium. Parallel search: Not feasible now (use property tests and fuzzing) |

Recommended order: 1a and 5 (fast wins with the demonstrated pattern),
then 3 (Kraft checker), then 1b/1c (bit writer and reader with loops),
then 2 (model-level round trips, then refinement), then 4, then 6.

Assumptions and taint budget: every receipt so far lists only Anneal's
baseline assumptions (four entries for Profile v2) and the single axiom
`propext`. CI should fail if `taint_reasons` is non-empty, if any axiom
other than `propext`, `Quot.sound`, or `Classical.choice` appears, or if
the assumption list grows, and should diff receipts with
`cargo anneal inspect --diff BASE HEAD --no-regressions`.

## 10. What is proven, assumed, and only tested

| Item | Status |
| :--- | :--- |
| `kraft_contribution`: total, panic-free with overflow checks, exact value | Proven by Anneal (receipt in `verification/spike/proofs/kraft_contribution/`) |
| `log2_floor_nonzero`: UB-free | Proven by Anneal (weak property) |
| `log2_floor_nonzero`: returns `floor(log2 x)` | Proven for a Lean model only; Rust tested (`cargo test`) |
| Spike `kraft_sum`, `write_bits` | Captured by Anneal; algorithm lemmas proven in the Lean model for `write_bits`; behavior only tested |
| `krapfli-verified` functions | See the status table in section 12 |
| Anneal's own semantics and pinned compiler | Assumed (receipt `assumptions`); Profile v2 is experimental |
| Patched aarch64-linux toolchain used locally | Assumed equivalent to the qualified x86_64 toolchain; not established |
| Everything in `crates/krapfli` itself | Not verified, except that the call sites in section 13 execute `krapfli-verified` functions. The glue around each call (argument and result conversion) is only tested |

## 11. Blockers and follow-ups

1. Run verification in x86_64 Linux CI with a pinned published
   `cargo-anneal` release; do not depend on the local arm64 build.
2. Consider reporting upstream: the aarch64-darwin build (missing `-lz`,
   a path test failure) and aarch64-linux build (unstable
   `-Clinker-features=-lld`, missing x86_64 `rust-std`) problems.
3. Next spike step: prove `write_bits` panic freedom (loop invariant plus
   `Vec::push`) to price target 1b before committing to the plan.
4. Decide whether to enable Docker Desktop's Rosetta emulation on
   developer Macs, which would allow running the published x86_64
   toolchain unpatched.

## 12. `krapfli-verified`: proof status

`crates/krapfli-verified` (no dependencies, `#![no_std]`,
`#![forbid(unsafe_code)]`) holds small functions written in Anneal's accepted
Rust subset that mirror krapfli semantics. Its README lists the three lint
deviations Anneal forces and every array-indexing site not yet covered by an
Anneal no-panic proof. `tests/cross_check.rs` compares every function with
krapfli: exhaustively for `literal_context_id` (4 x 256 x 256 inputs), the
code tables (every value below 2^17, every code, both limits), and short
Kraft vectors; with proptest for the rest. Since krapfli now calls most of
these functions (section 13), several of those comparisons check a function
against itself; section 13 says which, and which independent oracles remain.

Levels used below:

- **Anneal functional:** Anneal captured the compiled MIR (with
  `-Coverflow-checks=yes`) and the kernel checked a proof that, for every
  valid argument, the function terminates, does not panic, leaves caller
  memory unchanged, and returns exactly the value given by the spec.
- **Lean model only:** a hand-written Lean 4 transcription of the Rust
  function is proven correct with core Lean (no Mathlib). Nothing links the
  model to the compiled Rust; the Rust is only tested against krapfli.
- No function in the crate is at the "Anneal no-UB only" or "tested only"
  level: every function has at least a Lean model proof.

| Function | Property proven | Level | Receipt | Axioms | Lines of Lean | Check time | Maintenance hazards |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `distance::update_cache` | Returns the RFC 7932 section 4 cache: unchanged for code 0 or a dictionary reference, else `[distance, c0, c1, c2]`; total, panic-free | Anneal functional | `verification/proofs/update_cache/receipt.json` | `propext` | Spec 49, Proof 282 (incl. a 25-line symbolic-execution tree) | 52 s full verify, 2 s elaboration | The proof restates the symbolic-execution tree of the exact MIR; any change to the function body (even a reordering the compiler keeps) breaks `tree` and the tree must be regenerated. `exact_nd` reassembles Anneal's internal adequacy lemmas and may break on an Anneal upgrade. |
| `distance::resolve_short_code` | Returns an `i64` whose value is exactly the RFC 7932 section 4 short-code distance for codes 0 to 15 and 0 for codes 16 and up; none of the 12 checked `+`/`-` can overflow; total | Anneal functional | `verification/proofs/resolve_short_code/receipt.json` | `propext`, `Quot.sound`, `Classical.choice` | Spec 68, Proof 1204 (about 560 lines are the generated tree literal, about 50 copy Anneal's `SymTreeHoldsV2From` recursor for switch branches) | 56 s full verify, 3 s elaboration; needs `--lean-memory-mb 6144` (`anneal.args`) | Same tree hazard as above, and the tree is large (17 leaves). `SwHolds` copies the body of Anneal's `SymTreeHoldsV2From`; if Anneal changes that definition the proof breaks. Kernel replay exceeds Anneal's default Lean memory cap for the audit phase. |
| `bits::peek_bits` | Returns `acc mod 2^n` for `n <= 32` and 0 otherwise; the shift and the `- 1` cannot overflow; total | Anneal functional | `verification/proofs/peek_bits/receipt.json` | `propext`, `Quot.sound`, `Classical.choice` | Spec 46, Proof 336 (78-line generated tree) | 52 s full verify, 2 s elaboration | Tree hazard as above. |
| `bits::write_bits`, `bits::refill_byte`, `bits::consume_bits` | Value preservation (emitted bytes followed by pending bits equal old pending bits followed by new bits; `acc = peek + (acc >> n) * 2^n`), the invariant `acc < 2^n_acc` is preserved, every shift amount is below 64 and no intermediate reaches 2^64 | Lean model only | none | `propext`, `Quot.sound`, `Classical.choice` | 130 (`verification/proofs/bit_accumulator/Model.lean`) | under 1 s | The model is a hand transcription; Rust edits must be mirrored by hand. Rust tested against krapfli `BitWriter`/`BitReader`. |
| `kraft::kraft_sum`, `kraft::is_complete_code` | On at most 704 lengths each at most 15, the `u32` loop returns the exact `Σ 2^(15 - l)`, which is at most `704 * 2^14 < 2^32` (no wrap, no overflow panic, never equal to the sentinel); a longer slice or a length above 15 yields the sentinel; `is_complete_code` holds exactly when the length matches, the input is valid, at least two symbols are used, and the scaled sum is `2^15` | Lean model only | none | `propext`, `Quot.sound` | 173 (`verification/proofs/kraft_sum/Model.lean`) | under 1 s | Hand transcription. |
| `context::literal_context_id` | Below 64 for every mode and byte pair; only `mode mod 4` matters; Signed mode equals `8 * Lut2[p1] + Lut2[p2]`; `Lut2` equals the RFC 7932 section 7.1 range description | Lean model only | none | `propext`, `Quot.sound` | 133 (`verification/proofs/literal_context_id/Model.lean`) | 4 s | The three 256-entry tables are duplicated in Lean (copied from the Rust source by script); a table edit must be mirrored. |
| `tables::{insert_length,copy_length,block_count}_{encode,decode}` | For each table: contiguity, every in-range value encodes to a code whose extra bits fit and decodes back to the value; every valid `(code, extra)` decodes into range and encodes back to itself; all values fit below `u32::MAX`; `value - BASE[code]` never underflows | Lean model only | none | `propext`, `Quot.sound`, `Classical.choice` | 229 (`verification/proofs/length_tables/Model.lean`) | under 1 s | Hand transcription; tables duplicated in Lean. |

All Lean was checked with Lean 4.35.0 (Anneal's pinned toolchain inside the
container, and the same version via elan on the host). No proof contains
`sorry`, and no proof adds an axiom; the three axioms above are Lean's
standard ones (`Classical.choice` and `Quot.sound` enter through `omega`,
`by_cases`, and core lemmas). Finite domains are discharged only with
kernel-checked tactics: `decide` (for the 256-entry context tables and the
contiguity of the 24- and 26-entry code tables), `rfl` (the symbolic-execution
trees, which the kernel recomputes), and `omega` for linear arithmetic. No
proof uses `native_decide` or `bv_decide`.

### 12.1 Mutation checks

For each Anneal-verified function a bug was planted in a scratch copy inside
the container (never in the repository) and full verification was rerun.
Every mutant failed with `[FAIL] VERIFICATION FAILED (proof_failed in phase
`audit`, exit 1)`.

| Function | Mutation | Where the proof failed |
| :--- | :--- | :--- |
| `update_cache` | Rust: push `[distance, first, third, second]` | `tree` (symbolic execution no longer matches) |
| `update_cache` | Rust: `code == 1` instead of `code == 0` | `tree` |
| `update_cache` | Spec: `dist :: cache.take 2 ++ cache.drop 3` | semantic step (`rfl` fails on the pushed array) |
| `resolve_short_code` | Rust: code 13 returns `second + 3` | `tree` |
| `resolve_short_code` | Rust: code 4 returns `last - 2` | `tree` |
| `resolve_short_code` | Spec: code 13 means `second + 3` | semantic step (type mismatch at the code-13 leaf) |
| `peek_bits` | Rust: mask `(1 << n) >> 1` | `tree` |
| `peek_bits` | Rust: `n > 33` bound | `tree` |
| `peek_bits` | Spec: `acc % 2^(n + 1)` | semantic step |

Code mutations are caught already when the kernel recomputes the symbolic
execution tree, because each proof states the tree of the exact MIR. The spec
mutations show that the semantic part of each proof is also load-bearing.

### 12.2 Failures and what fixed them (verbatim errors)

- `resolve_short_code`, first full run: `[FAIL] VERIFICATION FAILED
  (tool_failed in phase `audit`, exit 2)` with `Detail : Lean exited with
  status 1: excessive memory consumption detected at 'interpreter'
  (potential solution: increase memory consumption threshold)`. Fixed by
  `--lean-memory-mb 6144` in `anneal.args` (`run-in-docker.sh` passes it on).
- `omega` in a proof module without an explicit import:
  ``Unknown constant `Lean.Omega.Int.ofNat_lt_of_lt` ``. Fixed by
  `import Init.Omega`; likewise ``Unknown constant `BitVec.toNat_ofNat` ``
  needed `import Init.Data.BitVec.Lemmas`.
- A spec doc comment containing `+/-` opened a nested Lean comment:
  `Detail : policy:header parser error in Spec`.
- `AutoProve` (Profile v1 only) cannot be used: every function in this crate
  captures as Profile v2 (tuples, arrays, or references in the signature or
  body). Trying it on `peek_bits` gave `` `rfl` cannot prove
  `AutoProve.autoVerifyAcyclic Captured.body_0 = true` ``.
- Not attempted with Anneal, and why: `kraft_sum`, `is_complete_code`, and the
  table encoders contain loops, which need cut points and hand-written loop
  invariants over Anneal's MIR semantics (Anneal's own array fixture proof is
  2173 lines; the spike's loop canary about 270 lines); `literal_context_id`
  and the decoders index constant arrays with a runtime index, which the
  bundled symbolic executor does not support; `write_bits`, `refill_byte`,
  `consume_bits` return tuples, which capture as Rust struct layouts with an
  extra layout check per leaf, and were deprioritized for time.

### 12.3 Effort

Approximate wall-clock time, including learning the symbolic executor for the
first proof: `update_cache` about 3 hours; `resolve_short_code` about 1 hour;
`peek_bits` about 30 minutes; the four Lean models about 1 hour 15 minutes in
total. The later Anneal proofs were fast because they reuse the same helper
lemmas (`exact_nd`, leaf lemmas, `SwHolds`).

### 12.4 Recommendation

Continue with Anneal for straight-line scalar and fixed-array functions:
with the helpers in these three proofs, a new function of this kind costs
about 300 to 600 lines and well under an hour, and the result is the
strongest level available (functional correctness of the compiled MIR with
overflow checks). Before writing more, move the shared helpers into one
proof module that every request lists, so a change in Anneal breaks one file
instead of every proof.

Do not use Anneal yet for loops (`kraft_sum`, the table encoders, bit-writer
flush loops) or constant-table lookups (`literal_context_id`): the cost is in
the hundreds to thousands of Lean lines per function, the tree-literal style
makes the proofs brittle against any code change, and the Lean models plus
exhaustive cross-checks already give good assurance for these small
functions. Revisit when Anneal ships loop-invariant automation or supports
dynamic array indexing in its symbolic executor.

## 13. Verified code on the krapfli call path

As of December 12, 2026, `crates/krapfli` depends on `krapfli-verified`
(`crates/krapfli/Cargo.toml`) and the following core call sites execute the
verified functions themselves. The verified crate is unchanged; every
adaptation (argument conversion, error mapping) is on the krapfli side.
Line numbers are for this date.

Anneal-verified (functional correctness of the compiled MIR):

| Verified function | krapfli call site | Reached from |
| :--- | :--- | :--- |
| `distance::resolve_short_code` | `DistanceCache::resolve`, `src/distance.rs:148` | decode: `parse/body.rs:222` (implicit distance) and `parse/body.rs:243` (short codes 0 to 15); interpret: `interpret/mod.rs:108-109` |
| `distance::update_cache` | `DistanceCache::update`, `src/distance.rs:163` (also behind the public `DistanceCache::push`, `src/distance.rs:153`) | decode and interpret: `ExecState::copy`, `src/exec.rs:160`, after every copy and dictionary reference |
| `bits::peek_bits` | `BitReader::peek`, `src/bit_reader.rs:66` | every prefix code symbol and every `BitReader::read` |

Lean model only (the model is proven; the Rust is linked to it only by tests):

| Verified function | krapfli call site | Reached from |
| :--- | :--- | :--- |
| `bits::consume_bits` | `BitReader::consume`, `src/bit_reader.rs:79` | every prefix code symbol and every `BitReader::read` |
| `bits::write_bits` | `BitWriter::put`, `src/bit_writer.rs:111` | every bit the serializer writes |
| `context::literal_context_id` | `literal_context`, `src/context.rs:51` | decode `parse/body.rs:194`, serializer `encode/walk.rs:122` |
| `tables::insert_length_decode`, `tables::copy_length_decode` | `parse/body.rs:135-146` through `read_coded_value`, `src/parse/header.rs:117` | decode, every command |
| `tables::block_count_decode` | `read_block_length`, `src/parse/header.rs:101-109` | decode, every block switch and first block count |
| `tables::insert_length_encode`, `tables::copy_length_encode` | `length_codes`, `src/interpret/validate.rs:17` and `:24`; lengths below 1024 are served from a table (`code_table`, `:39`) that these same functions fill once, and a test compares the table with them | IR validation (`check_command` in `interpret/validate.rs`) and the serializer (`encode/symbols.rs:43`, `encode/histogram.rs:125`, `encode/plan.rs:247`) |
| `tables::block_count_encode` | `exact_count`, `src/encode/symbols.rs:162` | serializer block counts |
| `kraft::is_complete_code` | `is_valid_code`, `src/prefix/mod.rs:66` (the `PrefixCode::Lengths` arm) | serializer: `encode/plan.rs` (reusing kept codes) and `prefix/optimize.rs` |

Not used, and why:

- `bits::refill_byte` is not called by `BitReader::refill`
  (`src/bit_reader.rs:47`). It re-checks its precondition `acc < 2^n_acc` for
  every input byte, and the compiler cannot remove that check because the
  invariant is a property of the struct. Measured on five large streams, the
  reader with `refill_byte` decoded about 12% slower in total (7% to 20% per
  stream) than the same code without it, far above the 3% budget. A
  branch-free variant (assigning the returned state unconditionally and
  bounding the loop at 8 bytes) was not faster. `refill` still does exactly
  the same arithmetic.
- `kraft::kraft_sum` is not called: krapfli's public `prefix::kraft_sum`
  returns `Option<u64>` for slices of any length, while the verified one
  returns a `u32` with a sentinel and rejects slices longer than 704. Making
  them agree would change a public signature. The decoder's own Kraft check
  (`prefix/read.rs`, `read_symbol_lengths`) is incremental and stops as soon
  as the code is full, so it cannot use either function.
- `is_valid_code` through `is_complete_code` rejects alphabets of more than
  704 symbols, which the old code accepted. No Brotli alphabet is that large
  and no caller passes one (the largest is the 704-symbol command alphabet).

Inlining: the verified functions carry no `#[inline]`. With the workspace
release profile (`lto = "thin"`, `codegen-units = 4`) every call above is
inlined (no `krapfli_verified` symbol remains in a release binary that only
decodes). One caveat: when the length decoders were passed as `fn` pointers,
`insert_length_decode` and `copy_length_decode` stayed out of line;
`read_coded_value` therefore takes `impl Fn`, which monomorphizes each call.

Decode speed (release profile, Apple Silicon, minimum over 12 interleaved
rounds of 5 decodes each, final code including the clippy migration; streams
made with the reference `brotli` 1.2.1 command line tool):

| Stream | Before (ms) | After (ms) | Change |
| :--- | ---: | ---: | ---: |
| silesia/dickens, q11 | 32.2 | 28.7 | -10.9% |
| silesia/mozilla, q9 | 182.9 | 184.9 | +1.1% |
| silesia/webster, q5 | 132.5 | 118.5 | -10.6% |
| silesia/xml, q11 | 6.8 | 6.3 | -7.4% |
| silesia/x-ray, q11 | 51.9 | 50.2 | -3.3% |
| Total | 406.3 | 388.6 | -4.4% |

The gain appeared when the length decoders became directly inlined calls
(`impl Fn` in `read_coded_value`); measured in isolation, the verified bit
reader calls (`peek_bits`, `consume_bits`) cost about 1% to 2%. Run-to-run
noise on this machine is about 1% to 2%.

Tests that remain independent of the verified code: `src/distance.rs`
(`resolve_and_update_match_reference`, against the previous implementation),
`src/context.rs` (`verified_matches_ported_tables_exhaustively`, against the
lookup tables ported from Google Brotli, now compiled only for tests), the
hand-computed vectors in the `bit_reader`, `bit_writer`, `tables`, and
`prefix` unit tests, the krapfli `CodeRange` tables and `find_code` (still
compared exhaustively in `krapfli-verified/tests/cross_check.rs`), and the
reference decoder differential tests. In `cross_check.rs`, the comparisons for
`resolve_short_code`, `update_cache`, `literal_context_id`, `peek_bits`,
`consume_bits`, and `write_bits` now compare a function with itself.

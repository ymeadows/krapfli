-- SPDX-License-Identifier: MIT
/-
Specification for `krapfli_verified::bits::peek_bits`
(crates/krapfli-verified/src/bits.rs).

HUMAN REVIEW SURFACE: this file states what is proven. Read it in full.

Claim: the body is captured with `-Coverflow-checks=yes`, and for EVERY valid
argument list `(acc: u64, n: u32)` the function terminates, returns normally
(no shift-overflow or subtraction-overflow panic), leaves caller memory
unchanged, and returns `acc mod 2^n` when `n <= 32` and `0` otherwise. Since
the bit reader is least-significant-bit first (RFC 7932 section 1.5.1),
`acc mod 2^n` is the integer formed by the next `n` pending bits.
-/
prelude
import Trusted.MirSemantics

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

def identity : String := "rust-path-v1::bits::peek_bits"

/-- The reference result: the low `n` bits of `acc` for `n <= 32`, else 0. -/
def peekRef (acc n : Nat) : Nat :=
  if n ≤ 32 then acc % 2 ^ n else 0

def property (p : Program) : Prop :=
  p.overflowChecks = true ∧
  match Trusted.MirSemantics.getElem? p.bodies 0 with
  | none => False
  | some body =>
    body.identity = identity ∧
    ∀ q : Query,
      ValidEntryArgsV2 body q →
      ¬ DivergesV2 (entryProgForBody p 0) q ∧
      match q.args with
      | [.scalar acc, .scalar n] =>
        ∃ out : Out,
          BehaviorV2 (entryProgForBody p 0) q (.returned out) ∧
          out.ret = .scalar ⟨.i64, false, BitVec.ofNat 128 (peekRef acc.bits.toNat n.bits.toNat)⟩ ∧
          out.callerMem = q.callerMem
      | _ => False

def specs : SpecsV2 := ⟨fun _ _ => True, property⟩

end Spec

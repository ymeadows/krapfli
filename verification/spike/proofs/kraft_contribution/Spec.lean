-- SPDX-License-Identifier: MIT
/-
Specification for `krapfli_spike::kraft_contribution` (verification/spike/src/lib.rs).

HUMAN REVIEW SURFACE: this file states what is proven. Read it in full.

Claim: the body is captured with `-Coverflow-checks=yes`, and for EVERY `u32`
argument the function terminates and returns normally (so no overflow
check, shift check, or other panic fires) with the value
`kraftNat len = if len = 0 ∨ 15 < len then 0 else 2 ^ (15 - len)`.
-/
prelude
import Trusted.MirSemantics

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

def kraftIdentity : String := "rust-path-v1::kraft_contribution"

/-- Mathematical meaning of `kraft_contribution`: the code length's share of
the Kraft sum, scaled by `2^15`. -/
def kraftNat (len : Nat) : Nat :=
  if len = 0 ∨ 15 < len then 0 else 2 ^ (15 - len)

def property (p : Program) : Prop :=
  p.overflowChecks = true ∧
  match Trusted.MirSemantics.getElem? p.bodies 0 with
  | none => False
  | some body =>
    body.identity = kraftIdentity ∧
    ∀ q : Query,
      ValidEntryArgsV2 body q →
      ¬ DivergesV2 (entryProgForBody p 0) q ∧
      match q.args with
      | [.scalar x] =>
        ∃ out : Out,
          BehaviorV2 (entryProgForBody p 0) q (.returned out) ∧
          out.ret =
            .scalar ⟨.i32, false, BitVec.ofNat 128 (kraftNat x.bits.toNat)⟩
      | _ => False

def specs : SpecsV2 := ⟨fun _ _ => True, property⟩

end Spec

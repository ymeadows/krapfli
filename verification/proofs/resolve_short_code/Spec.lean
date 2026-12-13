-- SPDX-License-Identifier: MIT
/-
Specification for `krapfli_verified::distance::resolve_short_code`
(crates/krapfli-verified/src/distance.rs).

HUMAN REVIEW SURFACE: this file states what is proven. Read it in full.

Claim: the body is captured with `-Coverflow-checks=yes`, and for EVERY valid
argument list `(cache: [u32; 4], code: u32)` the function terminates, returns
normally (in particular no arithmetic-overflow panic in any of the twelve
`last + k`, `last - k`, `second + k`, `second - k` branches), leaves caller memory unchanged, and
returns an `i64` whose two's-complement value is exactly the distance given by
the RFC 7932 section 4 short-code table (`rfcResolve` below). Codes 16 and up
are not short codes; the function returns 0 for them, which the caller treats
as invalid together with every other result <= 0.
-/
prelude
import Trusted.MirSemantics

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

def identity : String := "rust-path-v1::distance::resolve_short_code"

/-- RFC 7932 section 4, distance short codes 0 to 15. `last`, `second`,
`third`, `fourth` are the four most recent distances (cache entries 0 to 3). -/
def rfcResolve (last second third fourth : Int) : Nat → Int
  | 0 => last
  | 1 => second
  | 2 => third
  | 3 => fourth
  | 4 => last - 1
  | 5 => last + 1
  | 6 => last - 2
  | 7 => last + 2
  | 8 => last - 3
  | 9 => last + 3
  | 10 => second - 1
  | 11 => second + 1
  | 12 => second - 2
  | 13 => second + 2
  | 14 => second - 3
  | 15 => second + 3
  | _ => 0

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
      | [.array [.scalar a0, .scalar a1, .scalar a2, .scalar a3], .scalar code] =>
        ∃ out : Out,
          BehaviorV2 (entryProgForBody p 0) q (.returned out) ∧
          (∃ bits, out.ret = .scalar ⟨.i64, true, bits⟩ ∧
            decodeScalar ⟨.i64, true, bits⟩ =
              rfcResolve (decodeScalar a0) (decodeScalar a1) (decodeScalar a2)
                (decodeScalar a3) code.bits.toNat) ∧
          out.callerMem = q.callerMem
      | _ => False

def specs : SpecsV2 := ⟨fun _ _ => True, property⟩

end Spec

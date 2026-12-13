-- SPDX-License-Identifier: MIT
/-
Specification for `krapfli_verified::distance::update_cache`
(crates/krapfli-verified/src/distance.rs).

HUMAN REVIEW SURFACE: this file states what is proven. Read it in full.

Claim: the body is captured with `-Coverflow-checks=yes`, and for EVERY valid
argument list `(cache: [u32; 4], code: u32, distance: u32, is_dictionary_ref:
bool)` the function terminates, returns normally (no panic of any kind), leaves
caller memory unchanged, and returns the distance cache prescribed by RFC 7932
section 4: unchanged when the distance code is 0 or the distance is a static
dictionary reference, and otherwise the new distance pushed in front of the
three most recent entries.
-/
prelude
import Trusted.MirSemantics

namespace Spec

open Trusted.MirAst Trusted.MirSemantics

def identity : String := "rust-path-v1::distance::update_cache"

/-- RFC 7932 section 4 cache update on the four cache entries (any values):
no push for distance code 0 or a dictionary reference, otherwise push the
distance in front and drop the oldest entry. -/
def rfcUpdate (cache : List Val) (code : Nat) (dist : Val) (dict : Bool) : List Val :=
  if code = 0 ∨ dict = true then cache else dist :: cache.take 3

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
      | [.array cache, .scalar code, dist, .bool dict] =>
        ∃ out : Out,
          BehaviorV2 (entryProgForBody p 0) q (.returned out) ∧
          out.ret = .array (rfcUpdate cache code.bits.toNat dist dict) ∧
          out.callerMem = q.callerMem
      | _ => False

def specs : SpecsV2 := ⟨fun _ _ => True, property⟩

end Spec

-- SPDX-License-Identifier: MIT
/-
Generic Profile v2 stepping helpers for `u32` bodies.

Adapted from google/anneal `tests/cargo-anneal/tests/fixtures/profile_v2_overflow/StepLemmas.lean`
(Copyright 2026 The Fuchsia Authors; BSD-2-Clause OR Apache-2.0 OR MIT).
This is a `proof`-role module: it is checked by the Lean kernel and is not
part of the human review surface.
-/
prelude
import Init.Data.BitVec.Lemmas
import Anneal.MirWp.V2StepShield

namespace StepLemmas

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp

abbrev u32 (bits : BitVec 128) : Val := .scalar ⟨.i32, false, bits⟩
abbrev im (v : Val) : LocalSlot := .immediate (some v)
abbrev N : LocalSlot := .immediate none
abbrev D : LocalSlot := .dead

/-- Single-frame state at statement `i` of block `b` of body `0`. -/
abbrev st (b i : Nat) (l : List LocalSlot) (cm : CallerMemory)
    (m : MemoryState) : State :=
  stateV2 (frameV2 0 b i l) cm m

/-- Entry state of `body` for a query it accepts. -/
theorem initStateV2_ok {p : Program} {body : Body} {args : List Val}
    {cm : CallerMemory}
    (hPW : Nat.beq p.pointerWidthBits 64 = true)
    (hPV : Nat.beq p.mirProfileVersion 2 = true)
    (hEntry : Trusted.MirSemantics.getElem? p.bodies p.entryDefId = some body)
    (hNonEmpty : body.basicBlocks.isEmpty = false)
    (hArgLt : Nat.blt body.argumentCount body.locals.length = true)
    (hSto : storageAnnotationsInBounds body = true)
    (hDiscr : discriminantTypesValidV2 body = true)
    (hCast : castTypesValid body = true)
    (hLocs : body.locals.all isSupportedV2LocalTy = true)
    (hValid : ValidEntryArgsV2 body ⟨args, cm⟩)
    (hAct : assertConditionTypesValid body = true := by decide)
    (hNotExt : body.isExternal = false := by rfl)
    (hNoDyn : tyListHasDynV2
      ((body.locals.drop 1).take body.argumentCount) = false := by rfl)
    (hVt : ((p.vtables.isEmpty && body.vtables.isEmpty) ||
      vtableDescListBeq body.vtables p.vtables) = true := by rfl) :
    initStateV2 p ⟨args, cm⟩ = .ok (stateV2 (frameV2 p.entryDefId 0 0
      (initLocalsLoop body args 0 body.locals)) cm
      (entryMemoryForArgsV2 cm ((body.locals.drop 1).take body.argumentCount)
        args)) := by
  let ⟨hCM, hArgs, hRefs, hDisj, _⟩ := hValid
  exact Anneal.MirWp.initStateV2_ok_of hPW hPV hCM hEntry hNonEmpty hArgLt
    hSto hDiscr hCast hAct hLocs hArgs hRefs hDisj hNotExt hNoDyn hVt

theorem checkVal_u32 {bits : BitVec 128} (hT : truncateBits .i32 bits = bits) :
    checkValV2 (u32 bits) (.int .i32 false) = true :=
  checkVal_int_iff.mpr ⟨bits, rfl, hT⟩

/-- A query accepted by a `fn(u32)` body passes a single truncated `u32`. -/
theorem args_u32 {args : List Val}
    (h : checkArgsMatchV2 args [.int .i32 false] = true) :
    ∃ bits, args = [u32 bits] ∧ truncateBits .i32 bits = bits := by
  let ⟨v, hEq, hv⟩ := checkArgsMatchV2_singleton_inv h
  subst hEq
  cases v with
  | scalar sv =>
    let ⟨bits, hSv, hT⟩ := checkVal_int_iff.mp hv
    exact ⟨bits, by rw [hSv], hT⟩
  | optionVal o => cases o <;> cases hv
  | boxPtr _ o => cases o <;> cases hv
  | _ => cases hv

theorem decode_u32 {bits : BitVec 128} (hT : truncateBits .i32 bits = bits) :
    decodeScalar ⟨.i32, false, bits⟩ = Int.ofNat bits.toNat := by
  change Int.ofNat (truncateBits .i32 bits).toNat = _
  rw [hT]

end StepLemmas

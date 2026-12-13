-- SPDX-License-Identifier: MIT
/-
Proof that `kraft_contribution` meets `Spec.property`.
Strategy: symbolic stepping (`RunsV2`) for the two comparisons on the
symbolic argument, then case analysis: for `len > 15` the remaining run is
concrete; for `len ≤ 15` the argument is one of 16 literals and the whole
run is evaluated by the kernel (`⟨fuel, rfl⟩`).
-/
prelude
import Spec
import Expected
import StepLemmas

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp StepLemmas

noncomputable abbrev P : Program := entryProgForBody Captured.program 0

abbrev entryLocals (x : Val) : List LocalSlot := [N, im x, D, D, D, D, D, D, N, N]

noncomputable def retMem (cm : CallerMemory) (m : MemoryState) : CallerMemory :=
  extractReturnMemoryV2 cm m []

theorem run_lit (cm : CallerMemory) (m : MemoryState) (k : Nat) (hk : k < 16) :
    RunsV2 P (fun o => o = .returned ⟨u32 (BitVec.ofNat 128 (Spec.kraftNat k)), retMem cm m⟩)
      (st 0 0 (entryLocals (u32 (BitVec.ofNat 128 k))) cm m) := by
  match k, hk with
  | 0, _ => exact ⟨40, rfl⟩
  | 1, _ => exact ⟨40, rfl⟩
  | 2, _ => exact ⟨40, rfl⟩
  | 3, _ => exact ⟨40, rfl⟩
  | 4, _ => exact ⟨40, rfl⟩
  | 5, _ => exact ⟨40, rfl⟩
  | 6, _ => exact ⟨40, rfl⟩
  | 7, _ => exact ⟨40, rfl⟩
  | 8, _ => exact ⟨40, rfl⟩
  | 9, _ => exact ⟨40, rfl⟩
  | 10, _ => exact ⟨40, rfl⟩
  | 11, _ => exact ⟨40, rfl⟩
  | 12, _ => exact ⟨40, rfl⟩
  | 13, _ => exact ⟨40, rfl⟩
  | 14, _ => exact ⟨40, rfl⟩
  | 15, _ => exact ⟨40, rfl⟩
  | k + 16, h => exact absurd h (Nat.not_lt_of_le (Nat.le_add_left 16 k))


theorem int_beq_false {a b : Nat} (h : a ≠ b) :
    (Int.ofNat a == Int.ofNat b) = false :=
  decide_eq_false (fun e => h (Int.ofNat.inj e))

theorem bitvec_ofNat_toNat (b : BitVec 128) : BitVec.ofNat 128 b.toNat = b :=
  BitVec.eq_of_toNat_eq (by rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt b.isLt])

theorem kraftNat_big {n : Nat} (h : 15 < n) : Spec.kraftNat n = 0 := by
  unfold Spec.kraftNat
  exact if_pos (Or.inr h)

/-- The `len > 15` path, symbolic in `len`: `len == 0` is false, `len > 15`
is true, and the function returns `0` without reaching the subtraction. -/
theorem run_big (cm : CallerMemory) (m : MemoryState) (bits : BitVec 128)
    (hT : truncateBits .i32 bits = bits) (hBig : 15 < bits.toNat) :
    RunsV2 P (fun o => o = .returned ⟨u32 (BitVec.ofNat 128 0), retMem cm m⟩)
      (st 0 0 (entryLocals (u32 bits)) cm m) := by
  have hC := checkVal_u32 hT
  let x := im (u32 bits)
  have h0 : decodeScalar ⟨.i32, false, BitVec.ofNat 128 0⟩ = Int.ofNat 0 := rfl
  have h15 : decodeScalar ⟨.i32, false, BitVec.ofNat 128 15⟩ = Int.ofNat 15 := rfl
  have hEqStep : evalStepV2 P (st 0 3 [N, x, N, x, D, D, D, D, N, N] cm m) =
      .step (st 0 4 [N, x, im (.bool (Int.ofNat bits.toNat == Int.ofNat 0)),
        N, D, D, D, D, N, N] cm m) := by
    rw [← h0, ← decode_u32 hT]
    exact evalStepV2_assign_local rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok rfl rfl rfl)
  rw [int_beq_false (Nat.ne_of_gt (Nat.lt_of_le_of_lt (Nat.zero_le 15) hBig))]
    at hEqStep
  have hGtStep : evalStepV2 P
      (st 2 4 [N, x, N, D, N, x, D, D, N, N] cm m) =
      .step (st 2 5 [N, x, N,
        D, im (.bool (decide (Int.ofNat bits.toNat > Int.ofNat 15))), N,
        D, D, N, N] cm m) := by
    rw [← h15, ← decode_u32 hT]
    exact evalStepV2_assign_local rfl rfl rfl rfl rfl
      (writePlaceDestV2_immediate_ok rfl rfl rfl)
  have hd : decide (Int.ofNat bits.toNat > Int.ofNat 15) = true :=
    decide_eq_true (Int.ofNat_lt.mpr hBig)
  rw [hd] at hGtStep
  refine runsV2_step (s' := st 0 1 [N, x, N, D, D, D, D, D, N, N] cm m) rfl <|
    runsV2_step (s' := st 0 2 [N, x, N, N, D, D, D, D, N, N] cm m) rfl <|
    runsV2_step
      (evalStepV2_assign_local rfl rfl rfl rfl rfl
        (writePlaceDestV2_immediate_ok hC rfl rfl)) <|
    runsV2_step hEqStep ?_
  refine runsV2_step (s' := st 2 0 [N, x, N, N, D, D, D, D, N, N] cm m) rfl <|
    runsV2_step (s' := st 2 1 [N, x, N, D, D, D, D, D, N, N] cm m) rfl <|
    runsV2_step (s' := st 2 2 [N, x, N, D, N, D, D, D, N, N] cm m) rfl <|
    runsV2_step (s' := st 2 3 [N, x, N, D, N, N, D, D, N, N] cm m) rfl <|
    runsV2_step
      (evalStepV2_assign_local rfl rfl rfl rfl rfl
        (writePlaceDestV2_immediate_ok hC rfl rfl)) <|
    runsV2_step hGtStep ?_
  exact ⟨20, rfl⟩

theorem kraft_correct (q : Query)
    (hValid : ValidEntryArgsV2 Captured.body_0 q) :
    WellFormedV2 P q ∧ ¬ DivergesV2 P q ∧
    match q.args with
    | [.scalar x] =>
      ∃ out : Out, BehaviorV2 P q (.returned out) ∧
        out.ret = u32 (BitVec.ofNat 128 (Spec.kraftNat x.bits.toNat))
    | _ => False := by
  let ⟨bits, hArgs, hT⟩ := args_u32 hValid.2.1
  cases q with
  | mk args cm =>
    dsimp only at hArgs
    subst hArgs
    let out : Out := ⟨u32 (BitVec.ofNat 128 (Spec.kraftNat bits.toNat)),
      retMem cm (entryMemoryWithCaller cm)⟩
    have hInit : initStateV2 P ⟨[u32 bits], cm⟩ =
        .ok (st 0 0 (entryLocals (u32 bits)) cm (entryMemoryWithCaller cm)) :=
      initStateV2_ok rfl rfl rfl rfl rfl rfl rfl rfl rfl hValid
    have hRuns : RunsV2 P (fun o => o = .returned out)
        (st 0 0 (entryLocals (u32 bits)) cm (entryMemoryWithCaller cm)) := by
      cases Nat.decLt bits.toNat 16 with
      | isTrue hLt =>
        have hb := bitvec_ofNat_toNat bits
        have hr := run_lit cm (entryMemoryWithCaller cm) bits.toNat hLt
        rw [hb] at hr
        exact hr
      | isFalse hGe =>
        have hBig : 15 < bits.toNat := Nat.lt_of_not_le (fun h => hGe (Nat.lt_succ_of_le h))
        have hr := run_big cm (entryMemoryWithCaller cm) bits hT hBig
        have hk : Spec.kraftNat bits.toNat = 0 := kraftNat_big hBig
        change RunsV2 P (fun o => o = .returned
          ⟨u32 (BitVec.ofNat 128 (Spec.kraftNat bits.toNat)), _⟩) _
        rw [hk]
        exact hr
    let ⟨_, hExec⟩ := execProgV2_of_runsV2 hInit hRuns
    let ⟨hWf, hBeh, hNDiv, _⟩ := spec_and_behaviorV2_of_exec_eq hExec
    exact ⟨hWf, hNDiv, out, hBeh, rfl⟩

theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_⟩
  · intro defId body hFound
    cases defId with
    | zero =>
      have hEq : Captured.body_0 = body := Option.some.inj hFound
      subst hEq
      exact ⟨hFound, rfl, fun q hValid _ => (kraft_correct q hValid).1⟩
    | succ _ => cases hFound
  · exact ⟨rfl, rfl, fun q hValid => (kraft_correct q hValid).2⟩

end Proof

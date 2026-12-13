-- SPDX-License-Identifier: MIT
/-
Proof that `distance::update_cache` meets `Spec.property` (see Spec.lean).

Strategy: Anneal's bundled symbolic executor (`Anneal.MirSymExec.V2`) runs the
captured MIR with symbolic arguments; the kernel checks the resulting path tree
by `rfl` (`tree`). Each path is then discharged against `Spec.rfcUpdate`, and
`exact_nd` (the bundled adequacy argument, kept here so that it also returns
`¬ DivergesV2`) turns the tree into a statement about the real semantics.
-/
prelude
import Spec
import Expected
import Anneal.MirSymExec.V2

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.MirSymExec.V2

noncomputable abbrev P : Program := entryProgForBody Captured.program 0

theorem tree : symExecTreeV2 Captured.body_0 SymCutConfigV2.empty 200
    (initSymFrameV2 0 Captured.body_0) [] = .ok
  (.splitBool (.binOp .eq (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 0⟩)))
    [.checkVal (.arg 1) u32Ty,
     .checkVal (.binOp .eq (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 0⟩))) .bool]
    (.splitBool (.arg 3) [.checkVal (.arg 3) .bool]
      (.ret (.array u32Ty 4)
        (.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0), .projIndex 4 2 (.arg 0)])
        [.checkVal (.conc .unit) .unit,
         .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
         .checkVal (.projIndex 4 2 (.arg 0)) u32Ty, .checkVal (.arg 2) u32Ty,
         .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
         .checkVal (.projIndex 4 2 (.arg 0)) u32Ty, .checkVal (.arg 2) u32Ty,
         .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
         .checkVal (.projIndex 4 2 (.arg 0)) u32Ty,
         .checkVal (.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0),
            .projIndex 4 2 (.arg 0)]) (.array u32Ty 4)] .entry)
      (.ret (.array u32Ty 4) (.arg 0) [.checkVal (.arg 0) (.array u32Ty 4)] .entry))
    (.ret (.array u32Ty 4) (.arg 0) [.checkVal (.arg 0) (.array u32Ty 4)] .entry)) := rfl

theorem arr4_inv {v : Val} (h : checkValV2 v (.array u32Ty 4) = true) :
    ∃ x0 x1 x2 x3, v = .array [x0, x1, x2, x3] ∧ checkValV2 x0 u32Ty = true ∧
      checkValV2 x1 u32Ty = true ∧ checkValV2 x2 u32Ty = true ∧
      checkValV2 x3 u32Ty = true := by
  have g := fun k (hk : k < 4) => checkValV2_valProjIndex h hk
  cases v with
  | array vs =>
    have hLen : vs.length = 4 := Nat.eq_of_beq_eq_true (symBoolAndLeft h)
    match vs, hLen with
    | [x0, x1, x2, x3], _ =>
      let ⟨e0, h0, c0⟩ := g 0 (by decide)
      let ⟨e1, h1, c1⟩ := g 1 (by decide)
      let ⟨e2, h2, c2⟩ := g 2 (by decide)
      let ⟨e3, h3, c3⟩ := g 3 (by decide)
      cases h0; cases h1; cases h2; cases h3
      exact ⟨_, _, _, _, rfl, c0, c1, c2, c3⟩
  | boxPtr _ o => cases o <;> cases h
  | optionVal o => cases o <;> cases h
  | _ => cases h

theorem args_inv {args : List Val}
    (h : checkArgsMatchV2 args [.array u32Ty 4, u32Ty, u32Ty, .bool] = true) :
    ∃ x0 x1 x2 x3 code d dict, args = [.array [x0, x1, x2, x3], .scalar code, d, .bool dict] ∧
      checkValV2 x0 u32Ty = true ∧ checkValV2 x1 u32Ty = true ∧
      checkValV2 x2 u32Ty = true ∧ checkValV2 x3 u32Ty = true ∧
      code.width = .i32 ∧ code.signed = false ∧ code.wf = true ∧
      checkValV2 d u32Ty = true := by
  let ⟨a, r1, hA, hCa, hR1⟩ := checkArgsMatchV2_cons_iff.mp h
  let ⟨b, r2, hB, hCb, hR2⟩ := checkArgsMatchV2_cons_iff.mp hR1
  let ⟨c, r3, hC, hCc, hR3⟩ := checkArgsMatchV2_cons_iff.mp hR2
  let ⟨e, hE, hCe⟩ := checkArgsMatchV2_singleton_inv hR3
  subst hA; subst hB; subst hC; subst hE
  let ⟨x0, x1, x2, x3, hArr, c0, c1, c2, c3⟩ := arr4_inv hCa
  let ⟨code, hCode, hW, hS, hWf⟩ := checkValV2_int_inv hCb
  let ⟨dict, hDict⟩ := checkValV2_bool_iff.mp hCe
  subst hArr; subst hCode; subst hDict
  exact ⟨_, _, _, _, _, _, _, rfl, c0, c1, c2, c3, hW, hS, hWf, hCc⟩

theorem exact_nd {p : Program} {defId : DefId} {body : Body} {q : Query}
    {cuts : SymCutConfigV2} {fuel : Nat} {tree : SymTreeV2} {out : TerminalOut}
    (hBody : Trusted.MirSemantics.getElem? p.bodies defId = some body)
    (hAdm : BodyStaticAdmittedV2 p body = true)
    (hValid : ValidEntryArgsV2 body q)
    (hNoRaw : tyListHasRawPtrV2 ((body.locals.drop 1).take body.argumentCount) = false)
    (hArgLen : ∀ k, k < body.argumentCount →
      ∃ v, Trusted.MirSemantics.getElem? q.args k = some v)
    (hExec : symExecTreeV2 body cuts fuel (initSymFrameV2 defId body) [] = .ok tree)
    (hHolds : SymTreeHoldsV2 (entryProgForBody p defId) q (fun o => o = out)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False) tree) :
    WellFormedV2 (entryProgForBody p defId) q ∧
      BehaviorV2 (entryProgForBody p defId) q out ∧
      ¬ DivergesV2 (entryProgForBody p defId) q := by
  let ctx : BodyCtx := ⟨p, defId, body⟩
  have hInit := ctx.initStateV2_ok_frameV2 hBody hAdm hValid hNoRaw
  have hConc := initSymFrameV2_concretize (defId := defId) (cm := q.callerMem) hArgLen
  have hWf := initSymFrameV2_locals_wf defId body
  have hBody' : Trusted.MirSemantics.getElem? (entryProgForBody p defId).bodies defId =
      some body := hBody
  have hRuns := symExecTreeV2_sound hValid.1 (fun _ _ _ h => False.elim h)
    (fun _ _ _ _ _ _ h => False.elim h) hBody' rfl hWf hConc hExec hHolds
  let ⟨_, hExecProg⟩ := execProgV2_of_runsV2 hInit hRuns
  let ⟨hWf, hBeh, hND, _⟩ := spec_and_behaviorV2_of_exec_eq hExecProg
  exact ⟨hWf, hBeh, hND⟩

theorem u32_inv {v : Val} (h : checkValV2 v u32Ty = true) :
    ∃ b : BitVec 128, v = .scalar ⟨.i32, false, b⟩ ∧ truncateBits .i32 b = b := by
  let ⟨b, hv, ht⟩ := checkValV2_int_iff.mp h
  exact ⟨b, hv, ht⟩

theorem dec_u32 {b : BitVec 128} (hT : truncateBits .i32 b = b) :
    decodeScalar ⟨.i32, false, b⟩ = Int.ofNat b.toNat := by
  change Int.ofNat (truncateBits .i32 b).toNat = _
  rw [hT]

theorem upd_correct (q : Query) (hValid : ValidEntryArgsV2 Captured.body_0 q) :
    WellFormedV2 P q ∧ ¬ DivergesV2 P q ∧
    match q.args with
    | [.array cache, .scalar code, dist, .bool dict] =>
      ∃ out : Out, BehaviorV2 P q (.returned out) ∧
        out.ret = .array (Spec.rfcUpdate cache code.bits.toNat dist dict) ∧
        out.callerMem = q.callerMem
    | _ => False := by
  have hM : checkArgsMatchV2 q.args [.array u32Ty 4, u32Ty, u32Ty, .bool] = true := hValid.2.1
  let ⟨x0, x1, x2, x3, code, d, dict, hArgs, c0, c1, c2, c3, hW, hS, hWf, cd⟩ := args_inv hM
  let ⟨b0, e0, t0⟩ := u32_inv c0
  let ⟨b1, e1, t1⟩ := u32_inv c1
  let ⟨b2, e2, t2⟩ := u32_inv c2
  let ⟨b3, e3, t3⟩ := u32_inv c3
  let ⟨bd, ed, td⟩ := u32_inv cd
  subst e0; subst e1; subst e2; subst e3; subst ed
  cases code with
  | mk cw cs cb =>
  dsimp only at hW hS
  subst hW; subst hS
  have tc : truncateBits .i32 cb = cb := by
    unfold ScalarVal.wf at hWf; exact eq_of_beq hWf
  let cache : List Val := [.scalar ⟨.i32, false, b0⟩, .scalar ⟨.i32, false, b1⟩,
    .scalar ⟨.i32, false, b2⟩, .scalar ⟨.i32, false, b3⟩]
  let res : Val := .array (Spec.rfcUpdate cache cb.toNat (.scalar ⟨.i32, false, bd⟩) dict)
  have hArgLen : ∀ k, k < Captured.body_0.argumentCount →
      ∃ w, Trusted.MirSemantics.getElem? q.args k = some w := by
    intro k hk
    rw [hArgs]
    match k, hk with
    | 0, _ => exact ⟨_, rfl⟩
    | 1, _ => exact ⟨_, rfl⟩
    | 2, _ => exact ⟨_, rfl⟩
    | 3, _ => exact ⟨_, rfl⟩
  have hEq : (SymValV2.binOp .eq (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 0⟩))).evalInMem
      q.args q.callerMem = some (.bool (Int.ofNat cb.toNat == Int.ofNat 0)) := by
    rw [SymValV2.evalInMem_binOp, SymValV2.evalInMem_arg, SymValV2.evalInMem_conc, hArgs]
    dsimp only [Trusted.MirSemantics.getElem?, valBinOp?]
    rw [(evalBinOp_cmp_eq .i32 false cb (BitVec.ofNat 128 0)).1, dec_u32 tc]
    rfl
  have hCM := hValid.1
  have hArr4 : ∀ (a b c e : BitVec 128), truncateBits .i32 a = a → truncateBits .i32 b = b →
      truncateBits .i32 c = c → truncateBits .i32 e = e →
      checkValV2 (.array [.scalar ⟨.i32, false, a⟩, .scalar ⟨.i32, false, b⟩,
        .scalar ⟨.i32, false, c⟩, .scalar ⟨.i32, false, e⟩]) (.array u32Ty 4) = true := by
    intro a b c e ha hb hc he
    have ca : checkValV2 (.scalar ⟨.i32, false, a⟩) u32Ty = true := checkValV2_int_iff.mpr ⟨a, rfl, ha⟩
    have cb' : checkValV2 (.scalar ⟨.i32, false, b⟩) u32Ty = true := checkValV2_int_iff.mpr ⟨b, rfl, hb⟩
    have cc : checkValV2 (.scalar ⟨.i32, false, c⟩) u32Ty = true := checkValV2_int_iff.mpr ⟨c, rfl, hc⟩
    have ce : checkValV2 (.scalar ⟨.i32, false, e⟩) u32Ty = true := checkValV2_int_iff.mpr ⟨e, rfl, he⟩
    unfold checkValV2
    dsimp only [checkValUniformV2]
    rw [ca, cb', cc, ce]
    rfl
  have hArrC := hArr4 b0 b1 b2 b3 t0 t1 t2 t3
  have hArrP := hArr4 bd b0 b1 b2 td t0 t1 t2
  have hC1 : checkValV2 (.scalar ⟨.i32, false, cb⟩) u32Ty = true := checkValV2_int_iff.mpr ⟨cb, rfl, tc⟩
  have hHolds : SymTreeHoldsV2 P q (fun o => o = .returned ⟨res, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False)
      (.splitBool (.binOp .eq (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 0⟩)))
    [.checkVal (.arg 1) u32Ty,
     .checkVal (.binOp .eq (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 0⟩))) .bool]
    (.splitBool (.arg 3) [.checkVal (.arg 3) .bool]
      (.ret (.array u32Ty 4)
        (.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0), .projIndex 4 2 (.arg 0)])
        [.checkVal (.conc .unit) .unit,
         .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
         .checkVal (.projIndex 4 2 (.arg 0)) u32Ty, .checkVal (.arg 2) u32Ty,
         .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
         .checkVal (.projIndex 4 2 (.arg 0)) u32Ty, .checkVal (.arg 2) u32Ty,
         .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
         .checkVal (.projIndex 4 2 (.arg 0)) u32Ty,
         .checkVal (.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0),
            .projIndex 4 2 (.arg 0)]) (.array u32Ty 4)] .entry)
      (.ret (.array u32Ty 4) (.arg 0) [.checkVal (.arg 0) (.array u32Ty 4)] .entry))
    (.ret (.array u32Ty 4) (.arg 0) [.checkVal (.arg 0) (.array u32Ty 4)] .entry)) := by
    have hRetCache : SymTreeHoldsV2 P q (fun o => o = .returned ⟨.array cache, q.callerMem⟩)
        (fun _ _ _ => False) (fun _ _ _ _ _ _ => False)
        (.ret (.array u32Ty 4) (.arg 0) [.checkVal (.arg 0) (.array u32Ty 4)] .entry) := by
      have hEv : (SymValV2.arg 0).evalInMem q.args q.callerMem = some (.array cache) := by
        rw [hArgs]; rfl
      exact SymTreeHoldsV2.ret_entry ⟨⟨_, hEv, hArrC⟩, trivial⟩ hCM hEv rfl rfl rfl
    refine ⟨⟨⟨_, by rw [hArgs]; rfl, hC1⟩, ⟨_, hEq, rfl⟩, trivial⟩,
      _, hEq, ?_, ?_⟩
    · intro hb
      have hz : cb.toNat ≠ 0 := fun h => by rw [h] at hb; cases hb
      have hEvD : (SymValV2.arg 3).evalInMem q.args q.callerMem = some (.bool dict) := by
        rw [hArgs]; rfl
      refine ⟨⟨⟨_, hEvD, rfl⟩, trivial⟩, dict, hEvD, ?_, ?_⟩
      · intro hd
        subst hd
        have hRes : res = .array [.scalar ⟨.i32, false, bd⟩, .scalar ⟨.i32, false, b0⟩,
            .scalar ⟨.i32, false, b1⟩, .scalar ⟨.i32, false, b2⟩] := by
          dsimp only [res, Spec.rfcUpdate]
          rw [if_neg (fun h => h.elim hz (fun h2 => Bool.noConfusion h2))]
          rfl
        rw [hRes]
        have hEv : (SymValV2.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0),
            .projIndex 4 2 (.arg 0)]).evalInMem q.args q.callerMem =
            some (.array [.scalar ⟨.i32, false, bd⟩, .scalar ⟨.i32, false, b0⟩,
            .scalar ⟨.i32, false, b1⟩, .scalar ⟨.i32, false, b2⟩]) := by
          rw [hArgs]; rfl
        have p0 : (SymValV2.projIndex 4 0 (.arg 0)).evalInMem q.args q.callerMem =
            some (.scalar ⟨.i32, false, b0⟩) := by rw [hArgs]; rfl
        have p1 : (SymValV2.projIndex 4 1 (.arg 0)).evalInMem q.args q.callerMem =
            some (.scalar ⟨.i32, false, b1⟩) := by rw [hArgs]; rfl
        have p2 : (SymValV2.projIndex 4 2 (.arg 0)).evalInMem q.args q.callerMem =
            some (.scalar ⟨.i32, false, b2⟩) := by rw [hArgs]; rfl
        have a2 : (SymValV2.arg 2).evalInMem q.args q.callerMem =
            some (.scalar ⟨.i32, false, bd⟩) := by rw [hArgs]; rfl
        have hLeaf : SymTreeHoldsV2 P q (fun o => o = .returned ⟨.array [.scalar ⟨.i32, false, bd⟩,
            .scalar ⟨.i32, false, b0⟩, .scalar ⟨.i32, false, b1⟩, .scalar ⟨.i32, false, b2⟩],
            q.callerMem⟩) (fun _ _ _ => False) (fun _ _ _ _ _ _ => False)
            (.ret (.array u32Ty 4)
              (.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0), .projIndex 4 2 (.arg 0)])
              [.checkVal (.conc .unit) .unit,
               .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
               .checkVal (.projIndex 4 2 (.arg 0)) u32Ty, .checkVal (.arg 2) u32Ty,
               .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
               .checkVal (.projIndex 4 2 (.arg 0)) u32Ty, .checkVal (.arg 2) u32Ty,
               .checkVal (.projIndex 4 0 (.arg 0)) u32Ty, .checkVal (.projIndex 4 1 (.arg 0)) u32Ty,
               .checkVal (.projIndex 4 2 (.arg 0)) u32Ty,
               .checkVal (.array [.arg 2, .projIndex 4 0 (.arg 0), .projIndex 4 1 (.arg 0),
                  .projIndex 4 2 (.arg 0)]) (.array u32Ty 4)] .entry) :=
          SymTreeHoldsV2.ret_entry
            ⟨⟨_, rfl, rfl⟩, ⟨_, p0, c0⟩, ⟨_, p1, c1⟩, ⟨_, p2, c2⟩, ⟨_, a2, cd⟩,
             ⟨_, p0, c0⟩, ⟨_, p1, c1⟩, ⟨_, p2, c2⟩, ⟨_, a2, cd⟩,
             ⟨_, p0, c0⟩, ⟨_, p1, c1⟩, ⟨_, p2, c2⟩, ⟨_, hEv, hArrP⟩, trivial⟩
            hCM hEv rfl rfl rfl
        exact hLeaf
      · intro hd
        subst hd
        have hRes : res = .array cache := by
          dsimp only [res, Spec.rfcUpdate]
          rw [if_pos (Or.inr rfl)]
        rw [hRes]
        exact hRetCache
    · intro hb
      have hz : cb.toNat = 0 := by
        cases Nat.decEq cb.toNat 0 with
        | isTrue h => exact h
        | isFalse h =>
          have : (Int.ofNat cb.toNat == Int.ofNat 0) = false :=
            decide_eq_false (fun e => h (Int.ofNat.inj e))
          rw [this] at hb; cases hb
      have hRes : res = .array cache := by
        dsimp only [res, Spec.rfcUpdate]
        rw [if_pos (Or.inl hz)]
      rw [hRes]
      exact hRetCache
  have hNoRaw : tyListHasRawPtrV2 ((Captured.body_0.locals.drop 1).take Captured.body_0.argumentCount) = false := rfl
  let ⟨hWfP, hBeh, hND⟩ := exact_nd (p := Captured.program) (defId := 0) rfl rfl hValid hNoRaw hArgLen tree hHolds
  refine ⟨hWfP, hND, ?_⟩
  rw [hArgs]
  exact ⟨_, hBeh, rfl, rfl⟩

theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_⟩
  · intro defId body hFound
    cases defId with
    | zero =>
      have hEq : Captured.body_0 = body := Option.some.inj hFound
      subst hEq
      exact ⟨hFound, rfl, fun q hValid _ => (upd_correct q hValid).1⟩
    | succ _ => cases hFound
  · exact ⟨rfl, rfl, fun q hValid => (upd_correct q hValid).2⟩

end Proof

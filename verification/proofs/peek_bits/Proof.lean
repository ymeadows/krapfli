-- SPDX-License-Identifier: MIT
/-
Proof that `bits::peek_bits` meets `Spec.property` (see Spec.lean).

Strategy: Anneal's bundled symbolic executor runs the captured MIR with
symbolic arguments; the kernel checks the 2-leaf path tree by `rfl` (`tree`).
On the `n <= 32` path the proof evaluates `1u64 << n` to `2^n`, shows the
`- 1` cannot underflow, and rewrites `acc & (2^n - 1)` with the core lemma
`Nat.and_two_pow_sub_one_eq_mod`. Side conditions use `omega` (kernel-checked;
no `native_decide`, no `bv_decide`).
-/
prelude
import Spec
import Expected
import Anneal.MirSymExec.V2
import Init.Omega
import Init.Data.BitVec.Lemmas
import Init.Data.Nat.Bitwise.Lemmas

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.MirSymExec.V2

noncomputable abbrev P : Program := entryProgForBody Captured.program 0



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

theorem toNat_ofNat_small {n : Nat} (h : n < 18446744073709551616) : (BitVec.ofNat 128 n).toNat = n := by
  rw [BitVec.toNat_ofNat]; exact Nat.mod_eq_of_lt (Nat.lt_trans h (by decide))

theorem bv_ofNat_toNat (b : BitVec 128) : BitVec.ofNat 128 b.toNat = b :=
  BitVec.eq_of_toNat_eq (by rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt b.isLt])

noncomputable def peekTree : SymTreeV2 :=
  (SymTreeV2.splitBool
      (SymValV2.binOp BinOp.gt (SymValV2.arg 1)
        (SymValV2.conc (Val.scalar { width := IntWidth.i32, signed := false, bits := (BitVec.ofNat 128 32) })))
      [SymObligationV2.checkVal (SymValV2.arg 1) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal
          (SymValV2.binOp BinOp.gt (SymValV2.arg 1)
            (SymValV2.conc (Val.scalar { width := IntWidth.i32, signed := false, bits := (BitVec.ofNat 128 32) })))
          MirTy.bool]
      (SymTreeV2.assertGuard
        (SymValV2.binOp BinOp.lt (SymValV2.arg 1)
          (SymValV2.conc (Val.scalar { width := IntWidth.i32, signed := false, bits := (BitVec.ofNat 128 64) })))
        true
        [SymObligationV2.checkVal (SymValV2.conc Val.unit) MirTy.unit,
          SymObligationV2.checkVal (SymValV2.arg 0) (MirTy.int IntWidth.i64 false),
          SymObligationV2.checkVal (SymValV2.arg 1) (MirTy.int IntWidth.i32 false),
          SymObligationV2.checkVal
            (SymValV2.binOp BinOp.lt (SymValV2.arg 1)
              (SymValV2.conc (Val.scalar { width := IntWidth.i32, signed := false, bits := (BitVec.ofNat 128 64) })))
            MirTy.bool]
        (SymTreeV2.assertGuard
          (SymValV2.projField 1
            (SymValV2.binOp BinOp.subWithOverflow
              (SymValV2.binOp BinOp.shl
                (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                (SymValV2.arg 1))
              (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))))
          false
          [SymObligationV2.checkVal
              (SymValV2.binOp BinOp.shl
                (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                (SymValV2.arg 1))
              (MirTy.int IntWidth.i64 false),
            SymObligationV2.checkVal
              (SymValV2.binOp BinOp.subWithOverflow
                (SymValV2.binOp BinOp.shl
                  (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                  (SymValV2.arg 1))
                (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) })))
              (MirTy.tuple [MirTy.int IntWidth.i64 false, MirTy.bool]),
            SymObligationV2.checkVal
              (SymValV2.binOp BinOp.subWithOverflow
                (SymValV2.binOp BinOp.shl
                  (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                  (SymValV2.arg 1))
                (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) })))
              (MirTy.tuple [MirTy.int IntWidth.i64 false, MirTy.bool])]
          (SymTreeV2.ret (MirTy.int IntWidth.i64 false)
            (SymValV2.binOp BinOp.bitAnd (SymValV2.arg 0)
              (SymValV2.projField 0
                (SymValV2.binOp BinOp.subWithOverflow
                  (SymValV2.binOp BinOp.shl
                    (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                    (SymValV2.arg 1))
                  (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) })))))
            [SymObligationV2.checkVal
                (SymValV2.projField 0
                  (SymValV2.binOp BinOp.subWithOverflow
                    (SymValV2.binOp BinOp.shl
                      (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                      (SymValV2.arg 1))
                    (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))))
                (MirTy.int IntWidth.i64 false),
              SymObligationV2.checkVal
                (SymValV2.binOp BinOp.bitAnd (SymValV2.arg 0)
                  (SymValV2.projField 0
                    (SymValV2.binOp BinOp.subWithOverflow
                      (SymValV2.binOp BinOp.shl
                        (SymValV2.conc
                          (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) }))
                        (SymValV2.arg 1))
                      (SymValV2.conc
                        (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 1) })))))
                (MirTy.int IntWidth.i64 false)])))
      (SymTreeV2.ret (MirTy.int IntWidth.i64 false)
        (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 0) }))
        [SymObligationV2.checkVal
            (SymValV2.conc (Val.scalar { width := IntWidth.i64, signed := false, bits := (BitVec.ofNat 128 0) }))
            (MirTy.int IntWidth.i64 false)]))

theorem tree : symExecTreeV2 Captured.body_0 SymCutConfigV2.empty 200
    (initSymFrameV2 0 Captured.body_0) [] = .ok peekTree := rfl

theorem trunc_lt {w : IntWidth} {b : BitVec 128} (h : truncateBits w b = b) :
    b.toNat < intWidthModulus w := by
  have := toNat_truncateBits w b
  rw [h] at this
  rw [this]
  exact Nat.mod_lt _ (intWidth_modulus_pos w)

theorem uint_inv {v : Val} {w : IntWidth} (h : checkValV2 v (.int w false) = true) :
    ∃ b : BitVec 128, v = .scalar ⟨w, false, b⟩ ∧ truncateBits w b = b := by
  let ⟨b, hv, ht⟩ := checkValV2_int_iff.mp h
  exact ⟨b, hv, ht⟩

theorem uint_check {w : IntWidth} {b : BitVec 128} (h : b.toNat < intWidthModulus w) :
    checkValV2 (.scalar ⟨w, false, b⟩) (.int w false) = true :=
  checkValV2_int_iff.mpr ⟨b, rfl, truncateBits_of_toNat_lt h⟩

theorem tup_check_u {w : IntWidth} {r : BitVec 128} (h : r.toNat < intWidthModulus w) (f : Bool) :
    checkValV2 (.tuple [.scalar ⟨w, false, r⟩, .bool f]) (.tuple [.int w false, .bool]) = true := by
  have c := uint_check h
  unfold checkValV2
  unfold checkValV2List
  rw [c]
  rfl

theorem dec_u {w : IntWidth} {b : BitVec 128} (hT : truncateBits w b = b) :
    decodeScalar ⟨w, false, b⟩ = Int.ofNat b.toNat :=
  decodeScalar_unsigned_of_lt (trunc_lt hT)

theorem retU {q : Query} {x : SymValV2} {b : BitVec 128} (obs : List SymObligationV2)
    (hCM : validCallerMemory q.callerMem = true)
    (hObs : symObligationsHoldV2 q.args q.callerMem obs)
    (hx : x.evalInMem q.args q.callerMem = some (.scalar ⟨.i64, false, b⟩)) :
    SymTreeHoldsV2 P q (fun o => o = .returned ⟨.scalar ⟨.i64, false, b⟩, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False) (.ret (.int .i64 false) x obs) :=
  SymTreeHoldsV2.ret_entry hObs hCM hx rfl rfl rfl

theorem pow_bounds {n : Nat} (hn : n ≤ 32) : 1 ≤ 2 ^ n ∧ 2 ^ n ≤ 4294967296 :=
  ⟨Nat.one_le_two_pow, Nat.pow_le_pow_right (by decide) hn⟩

theorem peek_correct (q : Query) (hValid : ValidEntryArgsV2 Captured.body_0 q) :
    WellFormedV2 P q ∧ ¬ DivergesV2 P q ∧
    match q.args with
    | [.scalar acc, .scalar n] =>
      ∃ out : Out, BehaviorV2 P q (.returned out) ∧
        out.ret = .scalar ⟨.i64, false, BitVec.ofNat 128 (Spec.peekRef acc.bits.toNat n.bits.toNat)⟩ ∧
        out.callerMem = q.callerMem
    | _ => False := by
  have hM : checkArgsMatchV2 q.args [.int .i64 false, .int .i32 false] = true := hValid.2.1
  let ⟨va, r1, hA, hCa, hR1⟩ := checkArgsMatchV2_cons_iff.mp hM
  let ⟨vn, hN, hCn⟩ := checkArgsMatchV2_singleton_inv hR1
  let ⟨a, ea, ta⟩ := uint_inv hCa
  let ⟨n, en, tn⟩ := uint_inv hCn
  subst ea; subst en
  have hArgs : q.args = [.scalar ⟨.i64, false, a⟩, .scalar ⟨.i32, false, n⟩] := by
    rw [hA, hN]
  have ha : a.toNat < 18446744073709551616 := trunc_lt ta
  have hn : n.toNat < 4294967296 := trunc_lt tn
  have hCM := hValid.1
  have hArgLen : ∀ k, k < Captured.body_0.argumentCount →
      ∃ w, Trusted.MirSemantics.getElem? q.args k = some w := by
    intro k hk
    rw [hArgs]
    match k, hk with
    | 0, _ => exact ⟨_, rfl⟩
    | 1, _ => exact ⟨_, rfl⟩
  have hA0 : (SymValV2.arg 0).evalInMem q.args q.callerMem = some (.scalar ⟨.i64, false, a⟩) := by
    rw [hArgs]; rfl
  have hA1 : (SymValV2.arg 1).evalInMem q.args q.callerMem = some (.scalar ⟨.i32, false, n⟩) := by
    rw [hArgs]; rfl
  let res : BitVec 128 := BitVec.ofNat 128
    (if n.toNat ≤ 32 then a.toNat % 2 ^ n.toNat else 0)
  have hGt : (SymValV2.binOp .gt (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 32⟩))).evalInMem
      q.args q.callerMem = some (.bool (decide (Int.ofNat n.toNat > Int.ofNat 32))) := by
    rw [SymValV2.evalInMem_binOp, hA1, SymValV2.evalInMem_conc]
    dsimp only [valBinOp?]
    rw [(evalBinOp_cmp_eq .i32 false n (BitVec.ofNat 128 32)).2.2.2.2.1, dec_u tn]
    rfl
  have hHolds : SymTreeHoldsV2 P q (fun o => o = .returned ⟨.scalar ⟨.i64, false, res⟩, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False) peekTree := by
    refine ⟨⟨⟨_, hA1, hCn⟩, ⟨_, hGt, rfl⟩, trivial⟩, _, hGt, ?_, ?_⟩
    · intro hb
      have hle : n.toNat ≤ 32 := by
        cases Nat.decLe n.toNat 32 with
        | isTrue h => exact h
        | isFalse h =>
          have : decide (Int.ofNat n.toNat > Int.ofNat 32) = true :=
            decide_eq_true (by simp only [Int.ofNat_eq_natCast]; omega)
          rw [this] at hb; cases hb
      have hLt : (SymValV2.binOp .lt (.arg 1) (.conc (.scalar ⟨.i32, false, BitVec.ofNat 128 64⟩))).evalInMem
          q.args q.callerMem = some (.bool true) := by
        rw [SymValV2.evalInMem_binOp, hA1, SymValV2.evalInMem_conc]
        dsimp only [valBinOp?]
        rw [(evalBinOp_cmp_eq .i32 false n (BitVec.ofNat 128 64)).2.2.1, dec_u tn]
        have : decide (Int.ofNat n.toNat < decodeScalar ⟨.i32, false, BitVec.ofNat 128 64⟩) = true := by
          rw [dec_u (truncateBits_of_toNat_lt (by rw [toNat_ofNat_small (by decide)]; decide)),
            toNat_ofNat_small (by decide)]
          exact decide_eq_true (by simp only [Int.ofNat_eq_natCast]; omega)
        rw [this]
      obtain ⟨hP1, hP2⟩ := pow_bounds hle
      have hShl : (SymValV2.binOp .shl (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)) (.arg 1)).evalInMem
          q.args q.callerMem = some (.scalar ⟨.i64, false, BitVec.ofNat 128 (2 ^ n.toNat)⟩) := by
        rw [SymValV2.evalInMem_binOp, SymValV2.evalInMem_conc, hA1]
        dsimp only [valBinOp?]
        rw [evalBinOp_shl_unsigned_eq .i64 .i32 (by rw [toNat_ofNat_small (by decide)]; decide) hn,
          toNat_ofNat_small (by decide)]
        have e1 : Nat.mod n.toNat (IntWidth.i64).bitWidth = n.toNat := Nat.mod_eq_of_lt (by
          show n.toNat < 64; omega)
        have e2 : Nat.shiftLeft 1 n.toNat = 2 ^ n.toNat := by
          show 1 <<< n.toNat = _
          rw [Nat.shiftLeft_eq, Nat.one_mul]
        have e3 : Nat.mod (2 ^ n.toNat) (intWidthModulus .i64) = 2 ^ n.toNat := Nat.mod_eq_of_lt (by
          show 2 ^ n.toNat < 18446744073709551616; omega)
        rw [e1, e2, e3]
      generalize hPw : 2 ^ n.toNat = pw at hShl hP1 hP2
      have hpw : (BitVec.ofNat 128 pw).toNat = pw := toNat_ofNat_small (by omega)
      have hSub : (SymValV2.binOp .subWithOverflow
            (.binOp .shl (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)) (.arg 1))
            (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩))).evalInMem q.args q.callerMem =
          some (.tuple [.scalar ⟨.i64, false, BitVec.ofNat 128 (pw - 1)⟩, .bool false]) := by
        rw [SymValV2.evalInMem_binOp, hShl, SymValV2.evalInMem_conc]
        dsimp only [valBinOp?]
        rw [evalBinOp_subWithOverflow_unsigned_eq .i64 (by rw [hpw]; show pw < 18446744073709551616; omega)
          (by rw [toNat_ofNat_small (by decide)]; decide), hpw, toNat_ofNat_small (by decide)]
        have e4 : Nat.mod (pw + (intWidthModulus .i64 - 1)) (intWidthModulus .i64) = pw - 1 := by
          show (pw + (18446744073709551616 - 1)) % 18446744073709551616 = pw - 1
          omega
        have e5 : decide (pw < 1) = false := decide_eq_false (by omega)
        rw [e4, e5]
      have hpm : (BitVec.ofNat 128 (pw - 1)).toNat = pw - 1 := toNat_ofNat_small (by omega)
      have hF0 : (SymValV2.projField 0 (.binOp .subWithOverflow
            (.binOp .shl (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)) (.arg 1))
            (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)))).evalInMem q.args q.callerMem =
          some (.scalar ⟨.i64, false, BitVec.ofNat 128 (pw - 1)⟩) := by
        rw [SymValV2.evalInMem_projField, hSub]; rfl
      have hF1 : (SymValV2.projField 1 (.binOp .subWithOverflow
            (.binOp .shl (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)) (.arg 1))
            (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)))).evalInMem q.args q.callerMem =
          some (.bool false) := by
        rw [SymValV2.evalInMem_projField, hSub]; rfl
      have hRes : res = BitVec.ofNat 128 (a.toNat % pw) := by
        show BitVec.ofNat 128 (if n.toNat ≤ 32 then a.toNat % 2 ^ n.toNat else 0) = _
        rw [if_pos hle, hPw]
      have hAnd : (SymValV2.binOp .bitAnd (.arg 0) (.projField 0 (.binOp .subWithOverflow
            (.binOp .shl (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩)) (.arg 1))
            (.conc (.scalar ⟨.i64, false, BitVec.ofNat 128 1⟩))))).evalInMem q.args q.callerMem =
          some (.scalar ⟨.i64, false, res⟩) := by
        rw [SymValV2.evalInMem_binOp, hA0, hF0]
        dsimp only [valBinOp?]
        rw [evalBinOp_bitAnd_eq .i64 false a _ ha (by rw [hpm]; show pw - 1 < 18446744073709551616; omega), hpm]
        have e6 : Nat.land a.toNat (pw - 1) = a.toNat % pw := by
          rw [← hPw]; exact Nat.and_two_pow_sub_one_eq_mod a.toNat n.toNat
        rw [e6, hRes, truncateBits_of_toNat_lt (by
          rw [toNat_ofNat_small (Nat.lt_of_le_of_lt (Nat.mod_le _ _) ha)]
          exact Nat.lt_of_le_of_lt (Nat.mod_le _ _) ha)]
      have hResLt : res.toNat < intWidthModulus .i64 := by
        rw [hRes, toNat_ofNat_small (Nat.lt_of_le_of_lt (Nat.mod_le _ _) ha)]
        exact Nat.lt_of_le_of_lt (Nat.mod_le _ _) ha
      have kShl : checkValV2 (.scalar ⟨.i64, false, BitVec.ofNat 128 pw⟩) (.int .i64 false) = true :=
        uint_check (by rw [hpw]; show pw < 18446744073709551616; omega)
      have kTup := tup_check_u (w := .i64) (r := BitVec.ofNat 128 (pw - 1))
        (by rw [hpm]; show pw - 1 < 18446744073709551616; omega) false
      have kF0 : checkValV2 (.scalar ⟨.i64, false, BitVec.ofNat 128 (pw - 1)⟩) (.int .i64 false) = true :=
        uint_check (by rw [hpm]; show pw - 1 < 18446744073709551616; omega)
      exact ⟨⟨⟨_, rfl, rfl⟩, ⟨_, hA0, hCa⟩, ⟨_, hA1, hCn⟩, ⟨_, hLt, rfl⟩, trivial⟩, hLt,
        ⟨⟨_, hShl, kShl⟩, ⟨_, hSub, kTup⟩, ⟨_, hSub, kTup⟩, trivial⟩, hF1,
        retU _ hCM ⟨⟨_, hF0, kF0⟩, ⟨_, hAnd, uint_check hResLt⟩, trivial⟩ hAnd⟩
    · intro hb
      have hgt : ¬ n.toNat ≤ 32 := by
        intro h
        have : decide (Int.ofNat n.toNat > Int.ofNat 32) = false :=
          decide_eq_false (by simp only [Int.ofNat_eq_natCast]; omega)
        rw [this] at hb; cases hb
      have hRes : res = BitVec.ofNat 128 0 := by
        show BitVec.ofNat 128 (if n.toNat ≤ 32 then a.toNat % 2 ^ n.toNat else 0) = _
        rw [if_neg hgt]
      rw [hRes]
      exact retU _ hCM ⟨⟨_, rfl, rfl⟩, trivial⟩ rfl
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
      exact ⟨hFound, rfl, fun q hValid _ => (peek_correct q hValid).1⟩
    | succ _ => cases hFound
  · exact ⟨rfl, rfl, fun q hValid => (peek_correct q hValid).2⟩

end Proof

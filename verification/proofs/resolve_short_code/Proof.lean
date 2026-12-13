-- SPDX-License-Identifier: MIT
/-
Proof that `distance::resolve_short_code` meets `Spec.property` (see Spec.lean).

Strategy: Anneal's bundled symbolic executor (`Anneal.MirSymExec.V2`) runs the
captured MIR with symbolic arguments and the kernel checks the resulting
17-leaf path tree by `rfl` (`tree`). `leafSub` / `leafAdd` discharge the twelve
checked-arithmetic leaves once, generically (the overflow flag is shown false
because the operands are a u32 widened to i64 and a constant below 4).
`SwHolds` / `sw_pos` / `sw_neg` / `sw_nil` walk the `switchInt` branch list; each
step is one `by_cases` on the code value. `encI64` / `dec_enc` relate the
returned bit pattern to the integer in the spec. Arithmetic side conditions are
closed by `omega` (kernel-checked; no `native_decide`, no `bv_decide`).
-/
prelude
import Spec
import Expected
import Anneal.MirSymExec.V2
import Init.Omega
import Init.Data.BitVec.Lemmas

namespace Proof

open Trusted.MirAst Trusted.MirSemantics Anneal.MirWp Anneal.MirSymExec.V2

noncomputable abbrev P : Program := entryProgForBody Captured.program 0

theorem tup_check {r : BitVec 128} (h : r.toNat < 18446744073709551616) :
    checkValV2 (.tuple [.scalar ⟨.i64, true, r⟩, .bool false]) (.tuple [.int .i64 true, .bool]) = true := by
  have c : checkValV2 (.scalar ⟨.i64, true, r⟩) (.int .i64 true) = true :=
    checkValV2_int_iff.mpr ⟨r, rfl, truncateBits_of_toNat_lt h⟩
  unfold checkValV2
  unfold checkValV2List
  rw [c]
  rfl

theorem leafRet {q : Query} {x : SymValV2} {b : BitVec 128} (obs : List SymObligationV2)
    (hCM : validCallerMemory q.callerMem = true)
    (hObs : symObligationsHoldV2 q.args q.callerMem obs)
    (hx : x.evalInMem q.args q.callerMem = some (.scalar ⟨.i64, true, b⟩)) :
    SymTreeHoldsV2 P q (fun o => o = .returned ⟨.scalar ⟨.i64, true, b⟩, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False) (.ret (.int .i64 true) x obs) :=
  SymTreeHoldsV2.ret_entry hObs hCM hx rfl rfl rfl
theorem trunc32_lt {b : BitVec 128} (h : truncateBits .i32 b = b) : b.toNat < 4294967296 := by
  have := toNat_truncateBits .i32 b
  rw [h] at this
  rw [this]
  exact Nat.mod_lt _ (by decide)

theorem bv_ofNat_toNat (b : BitVec 128) : BitVec.ofNat 128 b.toNat = b :=
  BitVec.eq_of_toNat_eq (by rw [BitVec.toNat_ofNat, Nat.mod_eq_of_lt b.isLt])

theorem cast_u32_i64 {b : BitVec 128} (h : truncateBits .i32 b = b) :
    valIntCast? (.int .i64 true) (.scalar ⟨.i32, false, b⟩) = some (.scalar ⟨.i64, true, b⟩) := by
  have hl := trunc32_lt h
  dsimp only [valIntCast?]
  rw [evalIntToIntCast_unsigned]
  have e1 : Nat.mod b.toNat (intWidthModulus .i32) = b.toNat := Nat.mod_eq_of_lt hl
  have e2 : Nat.mod b.toNat (intWidthModulus .i64) = b.toNat :=
    Nat.mod_eq_of_lt (Nat.lt_trans hl (by decide))
  rw [e1, e2, bv_ofNat_toNat]

theorem i64_check {b : BitVec 128} (h : b.toNat < 18446744073709551616) :
    checkValV2 (.scalar ⟨.i64, true, b⟩) (.int .i64 true) = true :=
  checkValV2_int_iff.mpr ⟨b, rfl, truncateBits_of_toNat_lt h⟩

theorem sub_ok {b : BitVec 128} (hb : b.toNat < 4294967296) (d : Nat) (hd : d < 4) :
    valBinOp? .subWithOverflow (.scalar ⟨.i64, true, b⟩) (.scalar ⟨.i64, true, BitVec.ofNat 128 d⟩) =
      some (.tuple [.scalar ⟨.i64, true, BitVec.ofNat 128
        (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616)⟩, .bool false]) := by
  have hb64 : b.toNat < intWidthModulus .i64 := Nat.lt_trans hb (by decide)
  have hd' : (BitVec.ofNat 128 d).toNat = d := by
    rw [BitVec.toNat_ofNat]; exact Nat.mod_eq_of_lt (by omega)
  have hd64 : (BitVec.ofNat 128 d).toNat < intWidthModulus .i64 := by rw [hd']; exact Nat.lt_trans hd (by decide)
  dsimp only [valBinOp?]
  rw [evalBinOp_subWithOverflow_signed_eq .i64 hb64 hd64, hd']
  have h1 : decide (b.toNat < intWidthHalfModulus .i64) = true := decide_eq_true (Nat.lt_trans hb (by decide))
  have h2 : decide (d < intWidthHalfModulus .i64) = true := decide_eq_true (Nat.lt_trans hd (by decide))
  rw [h1, h2]
  rfl

theorem add_ok {b : BitVec 128} (hb : b.toNat < 4294967296) (d : Nat) (hd : d < 4) :
    valBinOp? .addWithOverflow (.scalar ⟨.i64, true, b⟩) (.scalar ⟨.i64, true, BitVec.ofNat 128 d⟩) =
      some (.tuple [.scalar ⟨.i64, true, BitVec.ofNat 128 (b.toNat + d)⟩, .bool false]) := by
  have hb64 : b.toNat < intWidthModulus .i64 := Nat.lt_trans hb (by decide)
  have hd' : (BitVec.ofNat 128 d).toNat = d := by
    rw [BitVec.toNat_ofNat]; exact Nat.mod_eq_of_lt (by omega)
  have hd64 : (BitVec.ofNat 128 d).toNat < intWidthModulus .i64 := by rw [hd']; exact Nat.lt_trans hd (by decide)
  dsimp only [valBinOp?]
  rw [evalBinOp_addWithOverflow_signed_eq .i64 hb64 hd64, hd']
  have hm : Nat.mod (b.toNat + d) (intWidthModulus .i64) = b.toNat + d :=
    Nat.mod_eq_of_lt (by change b.toNat + d < 18446744073709551616; omega)
  have h1 : decide (b.toNat < intWidthHalfModulus .i64) = true := decide_eq_true (Nat.lt_trans hb (by decide))
  have h2 : decide (d < intWidthHalfModulus .i64) = true := decide_eq_true (Nat.lt_trans hd (by decide))
  have h3 : decide (b.toNat + d < intWidthHalfModulus .i64) = true :=
    decide_eq_true (by change b.toNat + d < 9223372036854775808; omega)
  rw [hm, h1, h2, h3]
  rfl

theorem toNat_ofNat_small {n : Nat} (h : n < 18446744073709551616) : (BitVec.ofNat 128 n).toNat = n := by
  rw [BitVec.toNat_ofNat]; exact Nat.mod_eq_of_lt (Nat.lt_trans h (by decide))

theorem sub_dec {b : BitVec 128} (hb : b.toNat < 4294967296) (d : Nat) (hd : d < 4) :
    decodeScalar ⟨.i64, true, BitVec.ofNat 128
        (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616)⟩ =
      Int.ofNat b.toNat - Int.ofNat d := by
  rw [Int.ofNat_eq_natCast, Int.ofNat_eq_natCast]
  cases Nat.decLe d b.toNat with
  | isTrue hle =>
    have hv : Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616 = b.toNat - d := by
      show (b.toNat + (18446744073709551616 - d)) % 18446744073709551616 = b.toNat - d
      omega
    have hs : b.toNat - d < 18446744073709551616 := by omega
    rw [hv, decodeScalar_signed_of_lt_half (by rw [toNat_ofNat_small hs]; show b.toNat - d < 9223372036854775808; omega),
      toNat_ofNat_small hs, Int.ofNat_eq_natCast]
    omega
  | isFalse hlt =>
    have hv : Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616 =
        b.toNat + (18446744073709551616 - d) := by
      show (b.toNat + (18446744073709551616 - d)) % 18446744073709551616 = _
      omega
    have hs : b.toNat + (18446744073709551616 - d) < 18446744073709551616 := by omega
    rw [hv, decodeScalar_signed_of_ge_half (by rw [toNat_ofNat_small hs]; show 9223372036854775808 ≤ _; omega)
      (by rw [toNat_ofNat_small hs]; exact hs), toNat_ofNat_small hs]
    show Int.negSucc (18446744073709551616 - (b.toNat + (18446744073709551616 - d)) - 1) = _
    rw [Int.negSucc_eq]
    omega

theorem add_dec {b : BitVec 128} (hb : b.toNat < 4294967296) (d : Nat) (hd : d < 4) :
    decodeScalar ⟨.i64, true, BitVec.ofNat 128 (b.toNat + d)⟩ = Int.ofNat b.toNat + Int.ofNat d := by
  have hs : b.toNat + d < 18446744073709551616 := by omega
  rw [decodeScalar_signed_of_lt_half (by rw [toNat_ofNat_small hs]; show b.toNat + d < 9223372036854775808; omega),
    toNat_ofNat_small hs, Int.ofNat_eq_natCast, Int.ofNat_eq_natCast, Int.ofNat_eq_natCast]
  omega

noncomputable def I64 (d : Nat) : Val := .scalar ⟨.i64, true, BitVec.ofNat 128 d⟩

theorem leafSub {q : Query} {x : SymValV2} {b : BitVec 128} (d : Nat) (hd : d < 4)
    (hb : b.toNat < 4294967296)
    (hCM : validCallerMemory q.callerMem = true)
    (hx : x.evalInMem q.args q.callerMem = some (.scalar ⟨.i64, true, b⟩)) :
    SymTreeHoldsV2 P q (fun o => o = .returned ⟨.scalar ⟨.i64, true, BitVec.ofNat 128
        (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616)⟩, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False)
      (.assertGuard (.projField 1 (.binOp .subWithOverflow x (.conc (I64 d)))) false
        [.checkVal x (.int .i64 true),
         .checkVal (.binOp .subWithOverflow x (.conc (I64 d))) (.tuple [.int .i64 true, .bool]),
         .checkVal (.binOp .subWithOverflow x (.conc (I64 d))) (.tuple [.int .i64 true, .bool])]
        (.ret (.int .i64 true) (.projField 0 (.binOp .subWithOverflow x (.conc (I64 d))))
          [.checkVal (.projField 0 (.binOp .subWithOverflow x (.conc (I64 d)))) (.int .i64 true)])) := by
  have hBin : (SymValV2.binOp .subWithOverflow x (.conc (I64 d))).evalInMem q.args q.callerMem =
      some (.tuple [.scalar ⟨.i64, true, BitVec.ofNat 128
        (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616)⟩, .bool false]) := by
    rw [SymValV2.evalInMem_binOp, hx, SymValV2.evalInMem_conc]
    exact sub_ok hb d hd
  have hR : (BitVec.ofNat 128 (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616)).toNat
      < 18446744073709551616 := by
    rw [BitVec.toNat_ofNat]
    exact Nat.lt_of_le_of_lt (Nat.mod_le _ _) (Nat.mod_lt _ (by decide))
  have hF0 : (SymValV2.projField 0 (.binOp .subWithOverflow x (.conc (I64 d)))).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i64, true, BitVec.ofNat 128
        (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616)⟩) := by
    rw [SymValV2.evalInMem_projField, hBin]; rfl
  have hF1 : (SymValV2.projField 1 (.binOp .subWithOverflow x (.conc (I64 d)))).evalInMem q.args q.callerMem =
      some (.bool false) := by
    rw [SymValV2.evalInMem_projField, hBin]; rfl
  have hX : checkValV2 (.scalar ⟨.i64, true, b⟩) (.int .i64 true) = true :=
    i64_check (Nat.lt_trans hb (by decide))
  exact ⟨⟨⟨_, hx, hX⟩, ⟨_, hBin, tup_check hR⟩, ⟨_, hBin, tup_check hR⟩, trivial⟩, hF1,
    leafRet _ hCM ⟨⟨_, hF0, i64_check hR⟩, trivial⟩ hF0⟩

theorem leafAdd {q : Query} {x : SymValV2} {b : BitVec 128} (d : Nat) (hd : d < 4)
    (hb : b.toNat < 4294967296)
    (hCM : validCallerMemory q.callerMem = true)
    (hx : x.evalInMem q.args q.callerMem = some (.scalar ⟨.i64, true, b⟩)) :
    SymTreeHoldsV2 P q (fun o => o = .returned ⟨.scalar ⟨.i64, true, BitVec.ofNat 128
        (b.toNat + d)⟩, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False)
      (.assertGuard (.projField 1 (.binOp .addWithOverflow x (.conc (I64 d)))) false
        [.checkVal x (.int .i64 true),
         .checkVal (.binOp .addWithOverflow x (.conc (I64 d))) (.tuple [.int .i64 true, .bool]),
         .checkVal (.binOp .addWithOverflow x (.conc (I64 d))) (.tuple [.int .i64 true, .bool])]
        (.ret (.int .i64 true) (.projField 0 (.binOp .addWithOverflow x (.conc (I64 d))))
          [.checkVal (.projField 0 (.binOp .addWithOverflow x (.conc (I64 d)))) (.int .i64 true)])) := by
  have hBin : (SymValV2.binOp .addWithOverflow x (.conc (I64 d))).evalInMem q.args q.callerMem =
      some (.tuple [.scalar ⟨.i64, true, BitVec.ofNat 128 (b.toNat + d)⟩, .bool false]) := by
    rw [SymValV2.evalInMem_binOp, hx, SymValV2.evalInMem_conc]
    exact add_ok hb d hd
  have hR : (BitVec.ofNat 128 (b.toNat + d)).toNat < 18446744073709551616 := by
    rw [toNat_ofNat_small (by omega)]; omega
  have hF0 : (SymValV2.projField 0 (.binOp .addWithOverflow x (.conc (I64 d)))).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i64, true, BitVec.ofNat 128 (b.toNat + d)⟩) := by
    rw [SymValV2.evalInMem_projField, hBin]; rfl
  have hF1 : (SymValV2.projField 1 (.binOp .addWithOverflow x (.conc (I64 d)))).evalInMem q.args q.callerMem =
      some (.bool false) := by
    rw [SymValV2.evalInMem_projField, hBin]; rfl
  have hX : checkValV2 (.scalar ⟨.i64, true, b⟩) (.int .i64 true) = true :=
    i64_check (Nat.lt_trans hb (by decide))
  exact ⟨⟨⟨_, hx, hX⟩, ⟨_, hBin, tup_check hR⟩, ⟨_, hBin, tup_check hR⟩, trivial⟩, hF1,
    leafRet _ hCM ⟨⟨_, hF0, i64_check hR⟩, trivial⟩ hF0⟩



noncomputable def encI64 (z : Int) : BitVec 128 := BitVec.ofNat 128 (Int.toNat (z % 18446744073709551616))

theorem enc_nat {b : BitVec 128} (hb : b.toNat < 4294967296) : encI64 (Int.ofNat b.toNat) = b := by
  have h : Int.toNat (Int.ofNat b.toNat % 18446744073709551616) = b.toNat := by
    simp only [Int.ofNat_eq_natCast]; omega
  unfold encI64; rw [h, bv_ofNat_toNat]

theorem enc_sub {b : BitVec 128} (hb : b.toNat < 4294967296) (d : Nat) (hd : d < 4) :
    encI64 (Int.ofNat b.toNat - Int.ofNat d) =
      BitVec.ofNat 128 (Nat.mod (b.toNat + (18446744073709551616 - d)) 18446744073709551616) := by
  have h : Int.toNat ((Int.ofNat b.toNat - Int.ofNat d) % 18446744073709551616) =
      (b.toNat + (18446744073709551616 - d)) % 18446744073709551616 := by
    simp only [Int.ofNat_eq_natCast]; omega
  unfold encI64; rw [h]; rfl

theorem enc_add {b : BitVec 128} (hb : b.toNat < 4294967296) (d : Nat) (hd : d < 4) :
    encI64 (Int.ofNat b.toNat + Int.ofNat d) = BitVec.ofNat 128 (b.toNat + d) := by
  have h : Int.toNat ((Int.ofNat b.toNat + Int.ofNat d) % 18446744073709551616) = b.toNat + d := by
    simp only [Int.ofNat_eq_natCast]; omega
  unfold encI64; rw [h]

theorem dec_enc {z : Int} (h1 : -9223372036854775808 ≤ z) (h2 : z < 9223372036854775808) :
    decodeScalar ⟨.i64, true, encI64 z⟩ = z := by
  unfold encI64
  cases Int.decLt z 0 with
  | isFalse hnn =>
    have ht : Int.toNat (z % 18446744073709551616) < 9223372036854775808 := by omega
    have hs : Int.toNat (z % 18446744073709551616) < 18446744073709551616 := by omega
    rw [decodeScalar_signed_of_lt_half (by rw [toNat_ofNat_small hs]; exact ht), toNat_ofNat_small hs]
    simp only [Int.ofNat_eq_natCast]; omega
  | isTrue hneg =>
    have hs : Int.toNat (z % 18446744073709551616) < 18446744073709551616 := by omega
    rw [decodeScalar_signed_of_ge_half (by rw [toNat_ofNat_small hs]; show 9223372036854775808 ≤ _; omega)
      (by rw [toNat_ofNat_small hs]; exact hs), toNat_ofNat_small hs]
    show Int.negSucc (18446744073709551616 - Int.toNat (z % 18446744073709551616) - 1) = z
    rw [Int.negSucc_eq]
    omega

theorem rfc_bounds (a b c d : Int) (n : Nat) (ha : 0 ≤ a) (ha' : a < 4294967296) (hb : 0 ≤ b)
    (hb' : b < 4294967296) (hc : 0 ≤ c) (hc' : c < 4294967296) (hd : 0 ≤ d) (hd' : d < 4294967296) :
    -9223372036854775808 ≤ Spec.rfcResolve a b c d n ∧ Spec.rfcResolve a b c d n < 9223372036854775808 := by
  unfold Spec.rfcResolve
  split <;> omega

theorem rfc_default (a b c d : Int) (n : Nat) (h : 16 ≤ n) : Spec.rfcResolve a b c d n = 0 := by
  match n, h with
  | n + 16, _ => rfl

theorem beq_k {cb : BitVec 128} (tc : truncateBits .i32 cb = cb) (k : Nat) (hk : k < 4294967296) :
    (truncateBits .i32 cb == truncateBits .i32 (BitVec.ofNat 128 k)) = true ↔ cb.toNat = k := by
  have hkk : (BitVec.ofNat 128 k).toNat = k := toNat_ofNat_small (Nat.lt_trans hk (by decide))
  have tk : truncateBits .i32 (BitVec.ofNat 128 k) = BitVec.ofNat 128 k :=
    truncateBits_of_toNat_lt (by rw [hkk]; exact hk)
  rw [tc, tk, beq_iff_eq]
  constructor
  · intro e; rw [e, hkk]
  · intro e; apply BitVec.eq_of_toNat_eq; rw [e, hkk]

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

noncomputable def resTree : SymTreeV2 :=
  (SymTreeV2.splitInt IntWidth.i32 false (SymValV2.arg 1)
      [SymObligationV2.checkVal (SymValV2.projIndex 4 0 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal (SymValV2.projIndex 4 1 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal (SymValV2.projIndex 4 2 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal (SymValV2.projIndex 4 3 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal (SymValV2.projIndex 4 0 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal
          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
          (MirTy.int IntWidth.i64 true),
        SymObligationV2.checkVal (SymValV2.projIndex 4 1 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
        SymObligationV2.checkVal
          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
          (MirTy.int IntWidth.i64 true)]
      (SymSwitchBranchesV2.cons (BitVec.ofNat 128 0)
        (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
          [SymObligationV2.checkVal
              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
              (MirTy.int IntWidth.i64 true)])
        (SymSwitchBranchesV2.cons (BitVec.ofNat 128 1)
          (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
            [SymObligationV2.checkVal
                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                (MirTy.int IntWidth.i64 true)])
          (SymSwitchBranchesV2.cons (BitVec.ofNat 128 2)
            (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 2 (SymValV2.arg 0)))
              [SymObligationV2.checkVal (SymValV2.projIndex 4 2 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
                SymObligationV2.checkVal
                  (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 2 (SymValV2.arg 0)))
                  (MirTy.int IntWidth.i64 true)])
            (SymSwitchBranchesV2.cons (BitVec.ofNat 128 3)
              (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 3 (SymValV2.arg 0)))
                [SymObligationV2.checkVal (SymValV2.projIndex 4 3 (SymValV2.arg 0)) (MirTy.int IntWidth.i32 false),
                  SymObligationV2.checkVal
                    (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 3 (SymValV2.arg 0)))
                    (MirTy.int IntWidth.i64 true)])
              (SymSwitchBranchesV2.cons (BitVec.ofNat 128 4)
                (SymTreeV2.assertGuard
                  (SymValV2.projField 1
                    (SymValV2.binOp BinOp.subWithOverflow
                      (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                      (SymValV2.conc
                        (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                  false
                  [SymObligationV2.checkVal
                      (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                      (MirTy.int IntWidth.i64 true),
                    SymObligationV2.checkVal
                      (SymValV2.binOp BinOp.subWithOverflow
                        (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                        (SymValV2.conc
                          (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                      (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                    SymObligationV2.checkVal
                      (SymValV2.binOp BinOp.subWithOverflow
                        (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                        (SymValV2.conc
                          (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                      (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                  (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                    (SymValV2.projField 0
                      (SymValV2.binOp BinOp.subWithOverflow
                        (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                        (SymValV2.conc
                          (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                    [SymObligationV2.checkVal
                        (SymValV2.projField 0
                          (SymValV2.binOp BinOp.subWithOverflow
                            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                            (SymValV2.conc
                              (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                        (MirTy.int IntWidth.i64 true)]))
                (SymSwitchBranchesV2.cons (BitVec.ofNat 128 5)
                  (SymTreeV2.assertGuard
                    (SymValV2.projField 1
                      (SymValV2.binOp BinOp.addWithOverflow
                        (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                        (SymValV2.conc
                          (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                    false
                    [SymObligationV2.checkVal
                        (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                        (MirTy.int IntWidth.i64 true),
                      SymObligationV2.checkVal
                        (SymValV2.binOp BinOp.addWithOverflow
                          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                          (SymValV2.conc
                            (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                        (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                      SymObligationV2.checkVal
                        (SymValV2.binOp BinOp.addWithOverflow
                          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                          (SymValV2.conc
                            (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                        (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                    (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                      (SymValV2.projField 0
                        (SymValV2.binOp BinOp.addWithOverflow
                          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                          (SymValV2.conc
                            (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                      [SymObligationV2.checkVal
                          (SymValV2.projField 0
                            (SymValV2.binOp BinOp.addWithOverflow
                              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                              (SymValV2.conc
                                (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                          (MirTy.int IntWidth.i64 true)]))
                  (SymSwitchBranchesV2.cons (BitVec.ofNat 128 6)
                    (SymTreeV2.assertGuard
                      (SymValV2.projField 1
                        (SymValV2.binOp BinOp.subWithOverflow
                          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                          (SymValV2.conc
                            (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                      false
                      [SymObligationV2.checkVal
                          (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                          (MirTy.int IntWidth.i64 true),
                        SymObligationV2.checkVal
                          (SymValV2.binOp BinOp.subWithOverflow
                            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                            (SymValV2.conc
                              (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                          (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                        SymObligationV2.checkVal
                          (SymValV2.binOp BinOp.subWithOverflow
                            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                            (SymValV2.conc
                              (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                          (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                      (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                        (SymValV2.projField 0
                          (SymValV2.binOp BinOp.subWithOverflow
                            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                            (SymValV2.conc
                              (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                        [SymObligationV2.checkVal
                            (SymValV2.projField 0
                              (SymValV2.binOp BinOp.subWithOverflow
                                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                (SymValV2.conc
                                  (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                            (MirTy.int IntWidth.i64 true)]))
                    (SymSwitchBranchesV2.cons (BitVec.ofNat 128 7)
                      (SymTreeV2.assertGuard
                        (SymValV2.projField 1
                          (SymValV2.binOp BinOp.addWithOverflow
                            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                            (SymValV2.conc
                              (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                        false
                        [SymObligationV2.checkVal
                            (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                            (MirTy.int IntWidth.i64 true),
                          SymObligationV2.checkVal
                            (SymValV2.binOp BinOp.addWithOverflow
                              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                              (SymValV2.conc
                                (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                            (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                          SymObligationV2.checkVal
                            (SymValV2.binOp BinOp.addWithOverflow
                              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                              (SymValV2.conc
                                (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                            (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                        (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                          (SymValV2.projField 0
                            (SymValV2.binOp BinOp.addWithOverflow
                              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                              (SymValV2.conc
                                (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                          [SymObligationV2.checkVal
                              (SymValV2.projField 0
                                (SymValV2.binOp BinOp.addWithOverflow
                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                  (SymValV2.conc
                                    (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                              (MirTy.int IntWidth.i64 true)]))
                      (SymSwitchBranchesV2.cons (BitVec.ofNat 128 8)
                        (SymTreeV2.assertGuard
                          (SymValV2.projField 1
                            (SymValV2.binOp BinOp.subWithOverflow
                              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                              (SymValV2.conc
                                (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                          false
                          [SymObligationV2.checkVal
                              (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                              (MirTy.int IntWidth.i64 true),
                            SymObligationV2.checkVal
                              (SymValV2.binOp BinOp.subWithOverflow
                                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                (SymValV2.conc
                                  (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) })))
                              (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                            SymObligationV2.checkVal
                              (SymValV2.binOp BinOp.subWithOverflow
                                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                (SymValV2.conc
                                  (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) })))
                              (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                          (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                            (SymValV2.projField 0
                              (SymValV2.binOp BinOp.subWithOverflow
                                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                (SymValV2.conc
                                  (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                            [SymObligationV2.checkVal
                                (SymValV2.projField 0
                                  (SymValV2.binOp BinOp.subWithOverflow
                                    (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                    (SymValV2.conc
                                      (Val.scalar
                                        { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                                (MirTy.int IntWidth.i64 true)]))
                        (SymSwitchBranchesV2.cons (BitVec.ofNat 128 9)
                          (SymTreeV2.assertGuard
                            (SymValV2.projField 1
                              (SymValV2.binOp BinOp.addWithOverflow
                                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                (SymValV2.conc
                                  (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                            false
                            [SymObligationV2.checkVal
                                (SymValV2.intCast (MirTy.int IntWidth.i64 true) (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                (MirTy.int IntWidth.i64 true),
                              SymObligationV2.checkVal
                                (SymValV2.binOp BinOp.addWithOverflow
                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                  (SymValV2.conc
                                    (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) })))
                                (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                              SymObligationV2.checkVal
                                (SymValV2.binOp BinOp.addWithOverflow
                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                  (SymValV2.conc
                                    (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) })))
                                (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                            (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                              (SymValV2.projField 0
                                (SymValV2.binOp BinOp.addWithOverflow
                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                  (SymValV2.conc
                                    (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                              [SymObligationV2.checkVal
                                  (SymValV2.projField 0
                                    (SymValV2.binOp BinOp.addWithOverflow
                                      (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projIndex 4 0 (SymValV2.arg 0)))
                                      (SymValV2.conc
                                        (Val.scalar
                                          { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                                  (MirTy.int IntWidth.i64 true)]))
                          (SymSwitchBranchesV2.cons (BitVec.ofNat 128 10)
                            (SymTreeV2.assertGuard
                              (SymValV2.projField 1
                                (SymValV2.binOp BinOp.subWithOverflow
                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                  (SymValV2.conc
                                    (Val.scalar { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                              false
                              [SymObligationV2.checkVal
                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                  (MirTy.int IntWidth.i64 true),
                                SymObligationV2.checkVal
                                  (SymValV2.binOp BinOp.subWithOverflow
                                    (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                    (SymValV2.conc
                                      (Val.scalar
                                        { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                                  (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                                SymObligationV2.checkVal
                                  (SymValV2.binOp BinOp.subWithOverflow
                                    (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                    (SymValV2.conc
                                      (Val.scalar
                                        { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                                  (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                              (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                (SymValV2.projField 0
                                  (SymValV2.binOp BinOp.subWithOverflow
                                    (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                    (SymValV2.conc
                                      (Val.scalar
                                        { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                                [SymObligationV2.checkVal
                                    (SymValV2.projField 0
                                      (SymValV2.binOp BinOp.subWithOverflow
                                        (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                        (SymValV2.conc
                                          (Val.scalar
                                            { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                                    (MirTy.int IntWidth.i64 true)]))
                            (SymSwitchBranchesV2.cons (BitVec.ofNat 128 11)
                              (SymTreeV2.assertGuard
                                (SymValV2.projField 1
                                  (SymValV2.binOp BinOp.addWithOverflow
                                    (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                    (SymValV2.conc
                                      (Val.scalar
                                        { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                                false
                                [SymObligationV2.checkVal
                                    (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                    (MirTy.int IntWidth.i64 true),
                                  SymObligationV2.checkVal
                                    (SymValV2.binOp BinOp.addWithOverflow
                                      (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                      (SymValV2.conc
                                        (Val.scalar
                                          { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                                    (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                                  SymObligationV2.checkVal
                                    (SymValV2.binOp BinOp.addWithOverflow
                                      (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                      (SymValV2.conc
                                        (Val.scalar
                                          { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) })))
                                    (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                                (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                  (SymValV2.projField 0
                                    (SymValV2.binOp BinOp.addWithOverflow
                                      (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                      (SymValV2.conc
                                        (Val.scalar
                                          { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                                  [SymObligationV2.checkVal
                                      (SymValV2.projField 0
                                        (SymValV2.binOp BinOp.addWithOverflow
                                          (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                            (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                          (SymValV2.conc
                                            (Val.scalar
                                              { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 1) }))))
                                      (MirTy.int IntWidth.i64 true)]))
                              (SymSwitchBranchesV2.cons (BitVec.ofNat 128 12)
                                (SymTreeV2.assertGuard
                                  (SymValV2.projField 1
                                    (SymValV2.binOp BinOp.subWithOverflow
                                      (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                      (SymValV2.conc
                                        (Val.scalar
                                          { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                                  false
                                  [SymObligationV2.checkVal
                                      (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                      (MirTy.int IntWidth.i64 true),
                                    SymObligationV2.checkVal
                                      (SymValV2.binOp BinOp.subWithOverflow
                                        (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                        (SymValV2.conc
                                          (Val.scalar
                                            { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                                      (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                                    SymObligationV2.checkVal
                                      (SymValV2.binOp BinOp.subWithOverflow
                                        (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                        (SymValV2.conc
                                          (Val.scalar
                                            { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                                      (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                                  (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                    (SymValV2.projField 0
                                      (SymValV2.binOp BinOp.subWithOverflow
                                        (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                        (SymValV2.conc
                                          (Val.scalar
                                            { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                                    [SymObligationV2.checkVal
                                        (SymValV2.projField 0
                                          (SymValV2.binOp BinOp.subWithOverflow
                                            (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                              (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                            (SymValV2.conc
                                              (Val.scalar
                                                { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                                        (MirTy.int IntWidth.i64 true)]))
                                (SymSwitchBranchesV2.cons (BitVec.ofNat 128 13)
                                  (SymTreeV2.assertGuard
                                    (SymValV2.projField 1
                                      (SymValV2.binOp BinOp.addWithOverflow
                                        (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                        (SymValV2.conc
                                          (Val.scalar
                                            { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                                    false
                                    [SymObligationV2.checkVal
                                        (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                        (MirTy.int IntWidth.i64 true),
                                      SymObligationV2.checkVal
                                        (SymValV2.binOp BinOp.addWithOverflow
                                          (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                            (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                          (SymValV2.conc
                                            (Val.scalar
                                              { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                                        (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                                      SymObligationV2.checkVal
                                        (SymValV2.binOp BinOp.addWithOverflow
                                          (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                            (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                          (SymValV2.conc
                                            (Val.scalar
                                              { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) })))
                                        (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                                    (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                      (SymValV2.projField 0
                                        (SymValV2.binOp BinOp.addWithOverflow
                                          (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                            (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                          (SymValV2.conc
                                            (Val.scalar
                                              { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 2) }))))
                                      [SymObligationV2.checkVal
                                          (SymValV2.projField 0
                                            (SymValV2.binOp BinOp.addWithOverflow
                                              (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                                (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                              (SymValV2.conc
                                                (Val.scalar
                                                  { width := IntWidth.i64, signed := true,
                                                    bits := (BitVec.ofNat 128 2) }))))
                                          (MirTy.int IntWidth.i64 true)]))
                                  (SymSwitchBranchesV2.cons (BitVec.ofNat 128 14)
                                    (SymTreeV2.assertGuard
                                      (SymValV2.projField 1
                                        (SymValV2.binOp BinOp.subWithOverflow
                                          (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                            (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                          (SymValV2.conc
                                            (Val.scalar
                                              { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                                      false
                                      [SymObligationV2.checkVal
                                          (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                            (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                          (MirTy.int IntWidth.i64 true),
                                        SymObligationV2.checkVal
                                          (SymValV2.binOp BinOp.subWithOverflow
                                            (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                              (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                            (SymValV2.conc
                                              (Val.scalar
                                                { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) })))
                                          (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                                        SymObligationV2.checkVal
                                          (SymValV2.binOp BinOp.subWithOverflow
                                            (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                              (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                            (SymValV2.conc
                                              (Val.scalar
                                                { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) })))
                                          (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                                      (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                        (SymValV2.projField 0
                                          (SymValV2.binOp BinOp.subWithOverflow
                                            (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                              (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                            (SymValV2.conc
                                              (Val.scalar
                                                { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                                        [SymObligationV2.checkVal
                                            (SymValV2.projField 0
                                              (SymValV2.binOp BinOp.subWithOverflow
                                                (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                                  (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                                (SymValV2.conc
                                                  (Val.scalar
                                                    { width := IntWidth.i64, signed := true,
                                                      bits := (BitVec.ofNat 128 3) }))))
                                            (MirTy.int IntWidth.i64 true)]))
                                    (SymSwitchBranchesV2.cons (BitVec.ofNat 128 15)
                                      (SymTreeV2.assertGuard
                                        (SymValV2.projField 1
                                          (SymValV2.binOp BinOp.addWithOverflow
                                            (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                              (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                            (SymValV2.conc
                                              (Val.scalar
                                                { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 3) }))))
                                        false
                                        [SymObligationV2.checkVal
                                            (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                              (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                            (MirTy.int IntWidth.i64 true),
                                          SymObligationV2.checkVal
                                            (SymValV2.binOp BinOp.addWithOverflow
                                              (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                                (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                              (SymValV2.conc
                                                (Val.scalar
                                                  { width := IntWidth.i64, signed := true,
                                                    bits := (BitVec.ofNat 128 3) })))
                                            (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool]),
                                          SymObligationV2.checkVal
                                            (SymValV2.binOp BinOp.addWithOverflow
                                              (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                                (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                              (SymValV2.conc
                                                (Val.scalar
                                                  { width := IntWidth.i64, signed := true,
                                                    bits := (BitVec.ofNat 128 3) })))
                                            (MirTy.tuple [MirTy.int IntWidth.i64 true, MirTy.bool])]
                                        (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                          (SymValV2.projField 0
                                            (SymValV2.binOp BinOp.addWithOverflow
                                              (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                                (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                              (SymValV2.conc
                                                (Val.scalar
                                                  { width := IntWidth.i64, signed := true,
                                                    bits := (BitVec.ofNat 128 3) }))))
                                          [SymObligationV2.checkVal
                                              (SymValV2.projField 0
                                                (SymValV2.binOp BinOp.addWithOverflow
                                                  (SymValV2.intCast (MirTy.int IntWidth.i64 true)
                                                    (SymValV2.projIndex 4 1 (SymValV2.arg 0)))
                                                  (SymValV2.conc
                                                    (Val.scalar
                                                      { width := IntWidth.i64, signed := true,
                                                        bits := (BitVec.ofNat 128 3) }))))
                                              (MirTy.int IntWidth.i64 true)]))
                                      (SymSwitchBranchesV2.nil
                                        (SymTreeV2.ret (MirTy.int IntWidth.i64 true)
                                          (SymValV2.conc
                                            (Val.scalar
                                              { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 0) }))
                                          [SymObligationV2.checkVal
                                              (SymValV2.conc
                                                (Val.scalar
                                                  { width := IntWidth.i64, signed := true, bits := (BitVec.ofNat 128 0) }))
                                              (MirTy.int IntWidth.i64 true)])))))))))))))))))))

theorem tree : symExecTreeV2 Captured.body_0 SymCutConfigV2.empty 400
    (initSymFrameV2 0 Captured.body_0) [] = .ok resTree := rfl

theorem args_inv2 {args : List Val}
    (h : checkArgsMatchV2 args [.array u32Ty 4, u32Ty] = true) :
    ∃ x0 x1 x2 x3 code, args = [.array [x0, x1, x2, x3], .scalar code] ∧
      checkValV2 x0 u32Ty = true ∧ checkValV2 x1 u32Ty = true ∧
      checkValV2 x2 u32Ty = true ∧ checkValV2 x3 u32Ty = true ∧
      code.width = .i32 ∧ code.signed = false ∧ code.wf = true := by
  let ⟨a, r1, hA, hCa, hR1⟩ := checkArgsMatchV2_cons_iff.mp h
  let ⟨b, hB, hCb⟩ := checkArgsMatchV2_singleton_inv hR1
  subst hA; subst hB
  let ⟨x0, x1, x2, x3, hArr, c0, c1, c2, c3⟩ := arr4_inv hCa
  let ⟨code, hCode, hW, hS, hWf⟩ := checkValV2_int_inv hCb
  subst hArr; subst hCode
  exact ⟨_, _, _, _, _, rfl, c0, c1, c2, c3, hW, hS, hWf⟩


@[expose] def SwHolds (_p : Program) (q : Query)
    (base : MemoryState) (post : TerminalOut → Prop)
    (onCutBlock : BasicBlockId → FrameState → MemoryState → Prop)
    (onCutCall :
      DefId → List Val → LocalId → BasicBlockId → FrameState → MemoryState → Prop) :
    SymSwitchBranchesV2 → IntWidth → BitVec 128 → Prop :=
  @SymSwitchBranchesV2.rec
    (fun _ => Prop)
    (fun _ => IntWidth → BitVec 128 → Prop)
    (fun retTy val obs mem =>
      symObligationsHoldV2From q.args base obs ∧
      ∃ (memEnd : MemoryState) (retVal : Val),
        mem.evalFrom q.args base = some memEnd ∧
        val.evalFrom q.args base = some retVal ∧
        refsValidInMem memEnd retTy retVal = true ∧
        spansPairwiseDisjoint (valueAccessSpans memEnd retTy retVal) = true ∧
        post (.returned ⟨retVal, extractCallerMemory q.callerMem memEnd⟩))
    (fun cond obs _ _ ihFalse ihTrue =>
      symObligationsHoldV2From q.args base obs ∧
      ∃ b : Bool,
        cond.evalFrom q.args base = some (.bool b) ∧
        (b = false → ihFalse) ∧
        (b = true → ihTrue))
    (fun width signed discr obs _ ihBranches =>
      symObligationsHoldV2From q.args base obs ∧
      ∃ sv : ScalarVal,
        discr.evalFrom q.args base = some (.scalar sv) ∧
        sv.width = width ∧
        sv.signed = signed ∧
        sv.wf = true ∧
        ihBranches width sv.bits)
    (fun cond expected obs _ ihNext =>
      symObligationsHoldV2From q.args base obs ∧
      cond.evalFrom q.args base = some (.bool expected) ∧
      ihNext)
    (fun bb f obs =>
      symObligationsHoldV2From q.args base obs ∧
      ∃ (memState : MemoryState) (fr : FrameState),
        f.mem.evalFrom q.args base = some memState ∧
        f.concretizeFrom q.args base = some fr ∧
        onCutBlock bb fr memState)
    (fun callee argSvs dst tgt f obs =>
      symObligationsHoldV2From q.args base obs ∧
      ∃ (memState : MemoryState) (argVals : List Val) (fr : FrameState),
        f.mem.evalFrom q.args base = some memState ∧
        evalSymValsV2From q.args base argSvs = some argVals ∧
        f.concretizeFrom q.args base = some fr ∧
        onCutCall callee argVals dst tgt fr memState)
    (fun _ ihOtherwise _ _ => ihOtherwise)
    (fun caseBits _ _ ihTree ihRest w discrBits =>
      if truncateBits w discrBits == truncateBits w caseBits then
        ihTree
      else
        ihRest w discrBits)

theorem sw_pos {p : Program} {q : Query} {base : MemoryState} {post : TerminalOut → Prop}
    {ocb : BasicBlockId → FrameState → MemoryState → Prop}
    {occ : DefId → List Val → LocalId → BasicBlockId → FrameState → MemoryState → Prop}
    {c : BitVec 128} {t : SymTreeV2} {rest : SymSwitchBranchesV2} {w : IntWidth} {d : BitVec 128}
    (h : (truncateBits w d == truncateBits w c) = true)
    (ht : SymTreeHoldsV2From p q base post ocb occ t) :
    SwHolds p q base post ocb occ (.cons c t rest) w d := by
  show (if (truncateBits w d == truncateBits w c) = true then _ else _)
  rw [if_pos h]
  exact ht

theorem sw_neg {p : Program} {q : Query} {base : MemoryState} {post : TerminalOut → Prop}
    {ocb : BasicBlockId → FrameState → MemoryState → Prop}
    {occ : DefId → List Val → LocalId → BasicBlockId → FrameState → MemoryState → Prop}
    {c : BitVec 128} {t : SymTreeV2} {rest : SymSwitchBranchesV2} {w : IntWidth} {d : BitVec 128}
    (h : ¬ (truncateBits w d == truncateBits w c) = true)
    (hr : SwHolds p q base post ocb occ rest w d) :
    SwHolds p q base post ocb occ (.cons c t rest) w d := by
  show (if (truncateBits w d == truncateBits w c) = true then _ else _)
  rw [if_neg h]
  exact hr

theorem sw_nil {p : Program} {q : Query} {base : MemoryState} {post : TerminalOut → Prop}
    {ocb : BasicBlockId → FrameState → MemoryState → Prop}
    {occ : DefId → List Val → LocalId → BasicBlockId → FrameState → MemoryState → Prop}
    {o : SymTreeV2} {w : IntWidth} {d : BitVec 128}
    (ho : SymTreeHoldsV2From p q base post ocb occ o) :
    SwHolds p q base post ocb occ (.nil o) w d := ho

theorem splitInt_intro {p : Program} {q : Query} {base : MemoryState} {post : TerminalOut → Prop}
    {ocb : BasicBlockId → FrameState → MemoryState → Prop}
    {occ : DefId → List Val → LocalId → BasicBlockId → FrameState → MemoryState → Prop}
    {w : IntWidth} {s : Bool} {discr : SymValV2} {obs : List SymObligationV2}
    {br : SymSwitchBranchesV2} {sv : ScalarVal}
    (hObs : symObligationsHoldV2From q.args base obs)
    (hD : discr.evalFrom q.args base = some (.scalar sv))
    (hW : sv.width = w) (hS : sv.signed = s) (hWf : sv.wf = true)
    (hBr : SwHolds p q base post ocb occ br w sv.bits) :
    SymTreeHoldsV2From p q base post ocb occ (.splitInt w s discr obs br) :=
  ⟨hObs, sv, hD, hW, hS, hWf, hBr⟩

theorem res_correct (q : Query) (hValid : ValidEntryArgsV2 Captured.body_0 q) :
    WellFormedV2 P q ∧ ¬ DivergesV2 P q ∧
    match q.args with
    | [.array [.scalar a0, .scalar a1, .scalar a2, .scalar a3], .scalar code] =>
      ∃ out : Out, BehaviorV2 P q (.returned out) ∧
        (∃ bits, out.ret = .scalar ⟨.i64, true, bits⟩ ∧
          decodeScalar ⟨.i64, true, bits⟩ = Spec.rfcResolve (decodeScalar a0) (decodeScalar a1)
            (decodeScalar a2) (decodeScalar a3) code.bits.toNat) ∧
        out.callerMem = q.callerMem
    | _ => False := by
  have hM : checkArgsMatchV2 q.args [.array u32Ty 4, u32Ty] = true := hValid.2.1
  let ⟨x0, x1, x2, x3, code, hArgs, c0, c1, c2, c3, hW, hS, hWf⟩ := args_inv2 hM
  let ⟨b0, e0, t0⟩ := u32_inv c0
  let ⟨b1, e1, t1⟩ := u32_inv c1
  let ⟨b2, e2, t2⟩ := u32_inv c2
  let ⟨b3, e3, t3⟩ := u32_inv c3
  subst e0; subst e1; subst e2; subst e3
  cases code with
  | mk cw cs cb =>
  dsimp only at hW hS
  subst hW; subst hS
  have tc : truncateBits .i32 cb = cb := by
    unfold ScalarVal.wf at hWf; exact eq_of_beq hWf
  have hCM := hValid.1
  have hArgLen : ∀ k, k < Captured.body_0.argumentCount →
      ∃ w, Trusted.MirSemantics.getElem? q.args k = some w := by
    intro k hk
    rw [hArgs]
    match k, hk with
    | 0, _ => exact ⟨_, rfl⟩
    | 1, _ => exact ⟨_, rfl⟩
  have hb0 : b0.toNat < 4294967296 := trunc32_lt t0
  have hP0 : (SymValV2.projIndex 4 0 (.arg 0)).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i32, false, b0⟩) := by rw [hArgs]; rfl
  have hC0 : (SymValV2.intCast (.int .i64 true) (.projIndex 4 0 (.arg 0))).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i64, true, b0⟩) := by
    rw [SymValV2.evalInMem_intCast, hP0]; exact cast_u32_i64 t0
  have k0 : checkValV2 (.scalar ⟨.i64, true, b0⟩) (.int .i64 true) = true :=
    i64_check (Nat.lt_trans hb0 (by decide))
  have hb1 : b1.toNat < 4294967296 := trunc32_lt t1
  have hP1 : (SymValV2.projIndex 4 1 (.arg 0)).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i32, false, b1⟩) := by rw [hArgs]; rfl
  have hC1 : (SymValV2.intCast (.int .i64 true) (.projIndex 4 1 (.arg 0))).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i64, true, b1⟩) := by
    rw [SymValV2.evalInMem_intCast, hP1]; exact cast_u32_i64 t1
  have k1 : checkValV2 (.scalar ⟨.i64, true, b1⟩) (.int .i64 true) = true :=
    i64_check (Nat.lt_trans hb1 (by decide))
  have hb2 : b2.toNat < 4294967296 := trunc32_lt t2
  have hP2 : (SymValV2.projIndex 4 2 (.arg 0)).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i32, false, b2⟩) := by rw [hArgs]; rfl
  have hC2 : (SymValV2.intCast (.int .i64 true) (.projIndex 4 2 (.arg 0))).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i64, true, b2⟩) := by
    rw [SymValV2.evalInMem_intCast, hP2]; exact cast_u32_i64 t2
  have k2 : checkValV2 (.scalar ⟨.i64, true, b2⟩) (.int .i64 true) = true :=
    i64_check (Nat.lt_trans hb2 (by decide))
  have hb3 : b3.toNat < 4294967296 := trunc32_lt t3
  have hP3 : (SymValV2.projIndex 4 3 (.arg 0)).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i32, false, b3⟩) := by rw [hArgs]; rfl
  have hC3 : (SymValV2.intCast (.int .i64 true) (.projIndex 4 3 (.arg 0))).evalInMem q.args q.callerMem =
      some (.scalar ⟨.i64, true, b3⟩) := by
    rw [SymValV2.evalInMem_intCast, hP3]; exact cast_u32_i64 t3
  have k3 : checkValV2 (.scalar ⟨.i64, true, b3⟩) (.int .i64 true) = true :=
    i64_check (Nat.lt_trans hb3 (by decide))
  have a1 : (SymValV2.arg 1).evalInMem q.args q.callerMem = some (.scalar ⟨.i32, false, cb⟩) := by
    rw [hArgs]; rfl
  obtain ⟨rb, hRB⟩ : ∃ r, r = encI64 (Spec.rfcResolve (Int.ofNat b0.toNat) (Int.ofNat b1.toNat)
      (Int.ofNat b2.toNat) (Int.ofNat b3.toNat) cb.toNat) := ⟨_, rfl⟩
  have hHolds : SymTreeHoldsV2 P q (fun o => o = .returned ⟨.scalar ⟨.i64, true, rb⟩, q.callerMem⟩)
      (fun _ _ _ => False) (fun _ _ _ _ _ _ => False) resTree := by
    refine splitInt_intro (sv := ⟨.i32, false, cb⟩)
      ⟨⟨_, hP0, c0⟩, ⟨_, hP1, c1⟩, ⟨_, hP2, c2⟩, ⟨_, hP3, c3⟩, ⟨_, hP0, c0⟩, ⟨_, hC0, k0⟩,
      ⟨_, hP1, c1⟩, ⟨_, hC1, k1⟩, trivial⟩ a1 rfl rfl hWf ?_
    by_cases hK0 : cb.toNat = 0
    · refine sw_pos ((beq_k tc 0 (by decide)).mpr hK0) ?_
      have hK := hK0
      have e : rb = b0 := by rw [hRB, hK]; exact enc_nat hb0
      subst e
      exact leafRet _ hCM ⟨⟨_, hC0, k0⟩, trivial⟩ hC0
    refine sw_neg (fun h => hK0 ((beq_k tc 0 (by decide)).mp h)) ?_
    by_cases hK1 : cb.toNat = 1
    · refine sw_pos ((beq_k tc 1 (by decide)).mpr hK1) ?_
      have hK := hK1
      have e : rb = b1 := by rw [hRB, hK]; exact enc_nat hb1
      subst e
      exact leafRet _ hCM ⟨⟨_, hC1, k1⟩, trivial⟩ hC1
    refine sw_neg (fun h => hK1 ((beq_k tc 1 (by decide)).mp h)) ?_
    by_cases hK2 : cb.toNat = 2
    · refine sw_pos ((beq_k tc 2 (by decide)).mpr hK2) ?_
      have hK := hK2
      have e : rb = b2 := by rw [hRB, hK]; exact enc_nat hb2
      subst e
      exact leafRet _ hCM ⟨⟨_, hP2, c2⟩, ⟨_, hC2, k2⟩, trivial⟩ hC2
    refine sw_neg (fun h => hK2 ((beq_k tc 2 (by decide)).mp h)) ?_
    by_cases hK3 : cb.toNat = 3
    · refine sw_pos ((beq_k tc 3 (by decide)).mpr hK3) ?_
      have hK := hK3
      have e : rb = b3 := by rw [hRB, hK]; exact enc_nat hb3
      subst e
      exact leafRet _ hCM ⟨⟨_, hP3, c3⟩, ⟨_, hC3, k3⟩, trivial⟩ hC3
    refine sw_neg (fun h => hK3 ((beq_k tc 3 (by decide)).mp h)) ?_
    by_cases hK4 : cb.toNat = 4
    · refine sw_pos ((beq_k tc 4 (by decide)).mpr hK4) ?_
      have hK := hK4
      have e : rb = BitVec.ofNat 128 (Nat.mod (b0.toNat + (18446744073709551616 - 1)) 18446744073709551616) := by rw [hRB, hK]; exact enc_sub hb0 1 (by decide)
      subst e
      exact leafSub 1 (by decide) hb0 hCM hC0
    refine sw_neg (fun h => hK4 ((beq_k tc 4 (by decide)).mp h)) ?_
    by_cases hK5 : cb.toNat = 5
    · refine sw_pos ((beq_k tc 5 (by decide)).mpr hK5) ?_
      have hK := hK5
      have e : rb = BitVec.ofNat 128 (b0.toNat + 1) := by rw [hRB, hK]; exact enc_add hb0 1 (by decide)
      subst e
      exact leafAdd 1 (by decide) hb0 hCM hC0
    refine sw_neg (fun h => hK5 ((beq_k tc 5 (by decide)).mp h)) ?_
    by_cases hK6 : cb.toNat = 6
    · refine sw_pos ((beq_k tc 6 (by decide)).mpr hK6) ?_
      have hK := hK6
      have e : rb = BitVec.ofNat 128 (Nat.mod (b0.toNat + (18446744073709551616 - 2)) 18446744073709551616) := by rw [hRB, hK]; exact enc_sub hb0 2 (by decide)
      subst e
      exact leafSub 2 (by decide) hb0 hCM hC0
    refine sw_neg (fun h => hK6 ((beq_k tc 6 (by decide)).mp h)) ?_
    by_cases hK7 : cb.toNat = 7
    · refine sw_pos ((beq_k tc 7 (by decide)).mpr hK7) ?_
      have hK := hK7
      have e : rb = BitVec.ofNat 128 (b0.toNat + 2) := by rw [hRB, hK]; exact enc_add hb0 2 (by decide)
      subst e
      exact leafAdd 2 (by decide) hb0 hCM hC0
    refine sw_neg (fun h => hK7 ((beq_k tc 7 (by decide)).mp h)) ?_
    by_cases hK8 : cb.toNat = 8
    · refine sw_pos ((beq_k tc 8 (by decide)).mpr hK8) ?_
      have hK := hK8
      have e : rb = BitVec.ofNat 128 (Nat.mod (b0.toNat + (18446744073709551616 - 3)) 18446744073709551616) := by rw [hRB, hK]; exact enc_sub hb0 3 (by decide)
      subst e
      exact leafSub 3 (by decide) hb0 hCM hC0
    refine sw_neg (fun h => hK8 ((beq_k tc 8 (by decide)).mp h)) ?_
    by_cases hK9 : cb.toNat = 9
    · refine sw_pos ((beq_k tc 9 (by decide)).mpr hK9) ?_
      have hK := hK9
      have e : rb = BitVec.ofNat 128 (b0.toNat + 3) := by rw [hRB, hK]; exact enc_add hb0 3 (by decide)
      subst e
      exact leafAdd 3 (by decide) hb0 hCM hC0
    refine sw_neg (fun h => hK9 ((beq_k tc 9 (by decide)).mp h)) ?_
    by_cases hK10 : cb.toNat = 10
    · refine sw_pos ((beq_k tc 10 (by decide)).mpr hK10) ?_
      have hK := hK10
      have e : rb = BitVec.ofNat 128 (Nat.mod (b1.toNat + (18446744073709551616 - 1)) 18446744073709551616) := by rw [hRB, hK]; exact enc_sub hb1 1 (by decide)
      subst e
      exact leafSub 1 (by decide) hb1 hCM hC1
    refine sw_neg (fun h => hK10 ((beq_k tc 10 (by decide)).mp h)) ?_
    by_cases hK11 : cb.toNat = 11
    · refine sw_pos ((beq_k tc 11 (by decide)).mpr hK11) ?_
      have hK := hK11
      have e : rb = BitVec.ofNat 128 (b1.toNat + 1) := by rw [hRB, hK]; exact enc_add hb1 1 (by decide)
      subst e
      exact leafAdd 1 (by decide) hb1 hCM hC1
    refine sw_neg (fun h => hK11 ((beq_k tc 11 (by decide)).mp h)) ?_
    by_cases hK12 : cb.toNat = 12
    · refine sw_pos ((beq_k tc 12 (by decide)).mpr hK12) ?_
      have hK := hK12
      have e : rb = BitVec.ofNat 128 (Nat.mod (b1.toNat + (18446744073709551616 - 2)) 18446744073709551616) := by rw [hRB, hK]; exact enc_sub hb1 2 (by decide)
      subst e
      exact leafSub 2 (by decide) hb1 hCM hC1
    refine sw_neg (fun h => hK12 ((beq_k tc 12 (by decide)).mp h)) ?_
    by_cases hK13 : cb.toNat = 13
    · refine sw_pos ((beq_k tc 13 (by decide)).mpr hK13) ?_
      have hK := hK13
      have e : rb = BitVec.ofNat 128 (b1.toNat + 2) := by rw [hRB, hK]; exact enc_add hb1 2 (by decide)
      subst e
      exact leafAdd 2 (by decide) hb1 hCM hC1
    refine sw_neg (fun h => hK13 ((beq_k tc 13 (by decide)).mp h)) ?_
    by_cases hK14 : cb.toNat = 14
    · refine sw_pos ((beq_k tc 14 (by decide)).mpr hK14) ?_
      have hK := hK14
      have e : rb = BitVec.ofNat 128 (Nat.mod (b1.toNat + (18446744073709551616 - 3)) 18446744073709551616) := by rw [hRB, hK]; exact enc_sub hb1 3 (by decide)
      subst e
      exact leafSub 3 (by decide) hb1 hCM hC1
    refine sw_neg (fun h => hK14 ((beq_k tc 14 (by decide)).mp h)) ?_
    by_cases hK15 : cb.toNat = 15
    · refine sw_pos ((beq_k tc 15 (by decide)).mpr hK15) ?_
      have hK := hK15
      have e : rb = BitVec.ofNat 128 (b1.toNat + 3) := by rw [hRB, hK]; exact enc_add hb1 3 (by decide)
      subst e
      exact leafAdd 3 (by decide) hb1 hCM hC1
    refine sw_neg (fun h => hK15 ((beq_k tc 15 (by decide)).mp h)) ?_
    refine sw_nil ?_
    have hge : 16 ≤ cb.toNat := by omega
    have e : rb = BitVec.ofNat 128 0 := by rw [hRB, rfc_default _ _ _ _ _ hge]; rfl
    subst e
    exact leafRet _ hCM ⟨⟨_, rfl, rfl⟩, trivial⟩ rfl
  have hNoRaw : tyListHasRawPtrV2 ((Captured.body_0.locals.drop 1).take Captured.body_0.argumentCount) = false := rfl
  let ⟨hWfP, hBeh, hND⟩ := exact_nd (p := Captured.program) (defId := 0) rfl rfl hValid hNoRaw hArgLen tree hHolds
  refine ⟨hWfP, hND, ?_⟩
  rw [hArgs]
  refine ⟨_, hBeh, ⟨rb, rfl, ?_⟩, rfl⟩
  rw [hRB]
  dsimp only
  rw [dec_u32 t0, dec_u32 t1, dec_u32 t2, dec_u32 t3]
  have bd := rfc_bounds (Int.ofNat b0.toNat) (Int.ofNat b1.toNat) (Int.ofNat b2.toNat) (Int.ofNat b3.toNat)
    cb.toNat (Int.ofNat_nonneg _) (by simp only [Int.ofNat_eq_natCast]; omega) (Int.ofNat_nonneg _)
    (by simp only [Int.ofNat_eq_natCast]; omega) (Int.ofNat_nonneg _) (by simp only [Int.ofNat_eq_natCast]; omega)
    (Int.ofNat_nonneg _) (by simp only [Int.ofNat_eq_natCast]; omega)
  exact dec_enc bd.1 bd.2

theorem verify : Expected.claim := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, ?_, ?_⟩
  · intro defId body hFound
    cases defId with
    | zero =>
      have hEq : Captured.body_0 = body := Option.some.inj hFound
      subst hEq
      exact ⟨hFound, rfl, fun q hValid _ => (res_correct q hValid).1⟩
    | succ _ => cases hFound
  · exact ⟨rfl, rfl, fun q hValid => (res_correct q hValid).2⟩

end Proof

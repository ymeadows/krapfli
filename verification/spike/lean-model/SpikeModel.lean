-- SPDX-License-Identifier: MIT
/-
Plain Lean 4 models of the spike functions in `../src/lib.rs`, with proofs.

These are hand-written models, NOT extracted from the Rust code. They prove
that the algorithms are correct; they say nothing about the compiled Rust
unless an Anneal proof (see `../proofs/`) links the two. Check with:

    lean SpikeModel.lean      (Lean 4.35.0, core library only, no Mathlib)
-/

namespace KrapfliSpike

/-! ## `kraft_contribution` -/

def kraftContribution (len : Nat) : Nat :=
  if len = 0 ∨ len > 15 then 0 else 2 ^ (15 - len)

theorem kraftContribution_spec (len : Nat) :
    (1 ≤ len ∧ len ≤ 15 → kraftContribution len = 2 ^ (15 - len)) ∧
    (len = 0 ∨ 15 < len → kraftContribution len = 0) := by
  unfold kraftContribution
  constructor
  · intro h; exact ite_eq_right_iff.mpr (fun h' => absurd h' (by omega))
  · intro h; simp only [show (len = 0 ∨ len > 15) from by omega, ite_true]

/-- Every contribution fits in 16 bits, so a `u32` sum of up to `2^16`
symbols cannot overflow. -/
theorem kraftContribution_le (len : Nat) : kraftContribution len ≤ 2 ^ 14 := by
  unfold kraftContribution
  split
  · exact Nat.zero_le _
  · have : 15 - len ≤ 14 := by omega
    exact Nat.pow_le_pow_right (by decide) this

/-! ## `log2_floor_nonzero`: the same branch structure as the Rust code -/

/-- One binary-search step: if `v ≥ 2^k`, shift `v` right by `k` and add `k`. -/
def step (k : Nat) (vr : Nat × Nat) : Nat × Nat :=
  if vr.1 ≥ 2 ^ k then (vr.1 / 2 ^ k, vr.2 + k) else vr

def log2Floor (x : Nat) : Nat :=
  (step 1 (step 2 (step 4 (step 8 (step 16 (x, 0)))))).2

/-- Invariant: `v * 2^r ≤ x < (v + 1) * 2^r`, `v ≥ 1`, and `v < 2^(2k)`
before a step of size `k`. -/
def Inv (x : Nat) (s : Nat × Nat) (bound : Nat) : Prop :=
  s.1 * 2 ^ s.2 ≤ x ∧ x < (s.1 + 1) * 2 ^ s.2 ∧ 1 ≤ s.1 ∧ s.1 < bound

theorem step_inv (x k : Nat) (vr : Nat × Nat)
    (h : Inv x vr (2 ^ k * 2 ^ k)) : Inv x (step k vr) (2 ^ k) := by
  obtain ⟨v, r⟩ := vr
  obtain ⟨hlo, hhi, hv, hb⟩ := h
  dsimp only at hlo hhi hv hb
  have hpos : 0 < 2 ^ k := Nat.two_pow_pos k
  unfold step Inv
  dsimp only
  split
  · rename_i hge
    dsimp only
    have hq : v / 2 ^ k * 2 ^ k ≤ v := Nat.div_mul_le_self v (2 ^ k)
    have hq2 : v < (v / 2 ^ k + 1) * 2 ^ k := by
      have := Nat.lt_div_mul_add (a := v) hpos
      rw [Nat.add_mul, Nat.one_mul]; exact this
    rw [Nat.pow_add]
    refine ⟨?_, ?_, ?_, ?_⟩
    · calc v / 2 ^ k * (2 ^ r * 2 ^ k)
          = (v / 2 ^ k * 2 ^ k) * 2 ^ r := by
            rw [Nat.mul_comm (2 ^ r), ← Nat.mul_assoc]
        _ ≤ v * 2 ^ r := Nat.mul_le_mul_right _ hq
        _ ≤ x := hlo
    · calc x < (v + 1) * 2 ^ r := hhi
        _ ≤ ((v / 2 ^ k + 1) * 2 ^ k) * 2 ^ r := Nat.mul_le_mul_right _ hq2
        _ = (v / 2 ^ k + 1) * (2 ^ r * 2 ^ k) := by
            rw [Nat.mul_comm (2 ^ r), ← Nat.mul_assoc]
    · exact (Nat.le_div_iff_mul_le hpos).mpr (by rw [Nat.one_mul]; exact hge)
    · exact (Nat.div_lt_iff_lt_mul hpos).mpr hb
  · rename_i hlt
    exact ⟨hlo, hhi, hv, (Nat.lt_of_not_le hlt)⟩

theorem inv_weaken {x a b : Nat} {s : Nat × Nat} (h : Inv x s a) (hab : a ≤ b) :
    Inv x s b := ⟨h.1, h.2.1, h.2.2.1, Nat.lt_of_lt_of_le h.2.2.2 hab⟩

/-- `log2Floor x` is the floor of `log2 x` for every `x` in `1 .. 2^32`. -/
theorem log2Floor_correct (x : Nat) (h0 : 0 < x) (h32 : x < 2 ^ 32) :
    2 ^ log2Floor x ≤ x ∧ x < 2 ^ (log2Floor x + 1) := by
  have i0 : Inv x (x, 0) (2 ^ 16 * 2 ^ 16) :=
    ⟨by simp, by simp, h0, Nat.lt_of_lt_of_le h32 (by decide)⟩
  have i1 := step_inv x 16 _ i0
  have i2 := step_inv x 8 _ (inv_weaken i1 (by decide))
  have i3 := step_inv x 4 _ (inv_weaken i2 (by decide))
  have i4 := step_inv x 2 _ (inv_weaken i3 (by decide))
  have i5 := step_inv x 1 _ (inv_weaken i4 (by decide))
  unfold log2Floor
  generalize step 1 (step 2 (step 4 (step 8 (step 16 (x, 0))))) = s at i5
  obtain ⟨hlo, hhi, hv, hb⟩ := i5
  have hv1 : s.1 = 1 := by
    have : s.1 < 2 := hb
    omega
  rw [hv1] at hlo hhi
  refine ⟨by simpa using hlo, ?_⟩
  rw [Nat.pow_succ]
  simpa [Nat.mul_comm] using hhi

/-! ## Bit writer: appending bits preserves the stream value -/

/-- Little-endian value of a byte list. -/
def bytesVal : List Nat → Nat
  | [] => 0
  | b :: bs => b + 256 * bytesVal bs

structure BW where
  acc : Nat
  nAcc : Nat
  out : List Nat

/-- The whole stream as a number: flushed bytes, then pending bits. -/
def BW.val (w : BW) : Nat := bytesVal w.out + w.acc * 256 ^ w.out.length

def BW.inv (w : BW) : Prop := w.acc < 2 ^ w.nAcc ∧ (∀ b ∈ w.out, b < 256)

theorem bytesVal_append_single (bs : List Nat) (b : Nat) :
    bytesVal (bs ++ [b]) = bytesVal bs + b * 256 ^ bs.length := by
  induction bs with
  | nil => simp [bytesVal]
  | cons c cs ih =>
    simp only [List.cons_append, bytesVal, ih, List.length_cons, Nat.pow_succ]
    rw [Nat.mul_add, Nat.add_assoc]
    simp only [Nat.mul_comm, Nat.mul_left_comm]

/-- One flush iteration (`out.push(acc as u8); acc >>= 8; n_acc -= 8`)
leaves the stream value unchanged. -/
theorem flush_val (w : BW) :
    bytesVal (w.out ++ [w.acc % 256]) + (w.acc / 256) * 256 ^ (w.out.length + 1) = w.val := by
  unfold BW.val
  rw [bytesVal_append_single, Nat.pow_succ, Nat.add_assoc]
  congr 1
  conv => rhs; rw [← Nat.mod_add_div w.acc 256]
  rw [Nat.add_mul]
  congr 1
  rw [Nat.mul_comm (256 ^ w.out.length) 256, Nat.mul_left_comm, Nat.mul_assoc]

/-- Appending `n` bits with value `bits < 2^n` to a writer whose pending
bits number `nAcc` adds `bits * 2^(8 * |out| + nAcc)` to the stream value:
exactly the little-endian bit-packing rule of RFC 7932 section 1.5.1. -/
theorem append_val (w : BW) (n bits : Nat) :
    (BW.mk (w.acc + bits * 2 ^ w.nAcc) (w.nAcc + n) w.out).val =
      w.val + bits * 2 ^ (8 * w.out.length + w.nAcc) := by
  unfold BW.val
  dsimp only
  rw [Nat.add_mul, Nat.add_assoc, Nat.pow_add, Nat.pow_mul]
  simp only [Nat.mul_comm, Nat.mul_assoc, show (2:Nat) ^ 8 = 256 from rfl]

end KrapfliSpike

#print axioms KrapfliSpike.log2Floor_correct
#print axioms KrapfliSpike.kraftContribution_spec
#print axioms KrapfliSpike.flush_val
#print axioms KrapfliSpike.append_val

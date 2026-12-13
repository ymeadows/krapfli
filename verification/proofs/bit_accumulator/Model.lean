-- SPDX-License-Identifier: MIT
/-
Plain Lean 4 model of the bit accumulator functions `bits::write_bits`,
`bits::refill_byte` and `bits::consume_bits`
(crates/krapfli-verified/src/bits.rs), with proofs.

MODEL ONLY: hand-written transcriptions of the Rust functions, not extracted
from the compiled code. (`bits::peek_bits` has an Anneal functional proof in
verification/proofs/peek_bits; its reference function is `peekRef` below.)

Each `*Impl` mirrors the Rust code with Nat bitwise operators; the `u64` left
shifts are reduced `mod 2^64` as in Rust (overflow checks only test the shift
amount), and the theorems show the reduction never loses bits. Results:

* `write_spec`: on valid input, `write_bits` returns `(true, c mod 2^(8k), k,
  c / 2^(8k), t mod 8)` where `c = acc + bits * 2^n_acc`, `t = n_acc + n_bits`
  and `k = t / 8`; hence the emitted bytes followed by the new pending bits are
  the old pending bits followed by the new bits (value preservation), and the
  new state satisfies the invariant `acc < 2^n_acc` again. All shift amounts are
  below 64 and no intermediate value reaches 2^64.
* `refill_spec`: a refilled byte lands exactly above the pending bits.
* `consume_spec` with `peek_consume`: `acc = peek(acc, n) + (acc >> n) * 2^n`
  and the invariant is preserved.
-/

namespace KrapfliBits

theorem shr_eq_zero_iff (e k : Nat) : e >>> k = 0 ↔ e < 2 ^ k := by
  rw [Nat.shiftRight_eq_div_pow, Nat.div_eq_zero_iff]
  constructor
  · intro h; cases h with
    | inl h => exact absurd h (Nat.pos_iff_ne_zero.mp (Nat.two_pow_pos k))
    | inr h => exact h
  · intro h; exact Or.inr h

/-- `acc | (x * 2^n) = acc + x * 2^n` when `acc < 2^n`. -/
theorem or_mul_eq_add (acc x n : Nat) (h : acc < 2 ^ n) : acc ||| x * 2 ^ n = acc + x * 2 ^ n := by
  rw [Nat.or_comm, ← Nat.shiftLeft_eq, ← Nat.shiftLeft_add_eq_or_of_lt h, Nat.shiftLeft_eq, Nat.add_comm]

/-- `acc + x * 2^n < 2^(n + m)` when `acc < 2^n` and `x < 2^m`. -/
theorem add_mul_lt (acc x n m : Nat) (ha : acc < 2 ^ n) (hx : x < 2 ^ m) :
    acc + x * 2 ^ n < 2 ^ (n + m) := by
  have h1 : x * 2 ^ n + 2 ^ n ≤ 2 ^ m * 2 ^ n := by
    rw [← Nat.succ_mul]; exact Nat.mul_le_mul_right _ hx
  rw [Nat.pow_add, Nat.mul_comm (2 ^ n)]
  omega

def u64 : Nat := 2 ^ 64

def writeImpl (acc nAcc nBits bits : Nat) : Bool × Nat × Nat × Nat × Nat :=
  if nAcc > 7 ∨ nBits > 56 then (false, 0, 0, acc, nAcc)
  else if acc >>> nAcc ≠ 0 ∨ bits >>> nBits ≠ 0 then (false, 0, 0, acc, nAcc)
  else
    let combined := acc ||| ((bits <<< nAcc) % u64)
    let total := nAcc + nBits
    let nOut := total / 8
    let outBits := 8 * nOut
    let out := combined &&& (((1 <<< outBits) % u64) - 1)
    (true, out, nOut, combined >>> outBits, total % 8)

theorem write_spec (acc nAcc nBits bits : Nat) (h1 : nAcc ≤ 7) (h2 : nBits ≤ 56)
    (ha : acc < 2 ^ nAcc) (hb : bits < 2 ^ nBits) :
    let c := acc + bits * 2 ^ nAcc
    let t := nAcc + nBits
    writeImpl acc nAcc nBits bits = (true, c % 2 ^ (8 * (t / 8)), t / 8, c / 2 ^ (8 * (t / 8)), t % 8) ∧
      c % 2 ^ (8 * (t / 8)) + c / 2 ^ (8 * (t / 8)) * 2 ^ (8 * (t / 8)) = c ∧
      c / 2 ^ (8 * (t / 8)) < 2 ^ (t % 8) ∧ t < 64 ∧ c < u64 := by
  intro c t
  have hct : c < 2 ^ t := add_mul_lt acc bits nAcc nBits ha hb
  have ht : t < 64 := by omega
  have hcu : c < u64 := Nat.lt_of_lt_of_le hct (Nat.pow_le_pow_right (by decide) (by omega))
  have hsh : (bits <<< nAcc) % u64 = bits * 2 ^ nAcc := by
    rw [Nat.shiftLeft_eq]; exact Nat.mod_eq_of_lt (by omega)
  have hone : (1 <<< (8 * ((nAcc + nBits) / 8))) % u64 = 2 ^ (8 * ((nAcc + nBits) / 8)) := by
    rw [Nat.shiftLeft_eq, Nat.one_mul]
    exact Nat.mod_eq_of_lt (Nat.pow_lt_pow_right (by decide) (by omega))
  have hsplit : 2 ^ t = 2 ^ (8 * (t / 8)) * 2 ^ (t % 8) := by
    rw [← Nat.pow_add, Nat.div_add_mod]
  refine ⟨?_, Nat.mod_add_div' c _, ?_, ht, hcu⟩
  · unfold writeImpl
    rw [if_neg (by omega), if_neg (by
      rw [ne_eq, ne_eq, shr_eq_zero_iff, shr_eq_zero_iff]; exact fun h => h.elim (· ha) (· hb))]
    simp only [hsh, hone, or_mul_eq_add acc bits nAcc ha, Nat.and_two_pow_sub_one_eq_mod,
      Nat.shiftRight_eq_div_pow]
    rfl
  · rw [Nat.div_lt_iff_lt_mul (Nat.two_pow_pos _), Nat.mul_comm, ← hsplit]
    exact hct

def refillImpl (acc nAcc byte : Nat) : Bool × Nat × Nat :=
  if nAcc > 56 then (false, acc, nAcc)
  else if acc >>> nAcc ≠ 0 then (false, acc, nAcc)
  else (true, acc ||| ((byte <<< nAcc) % u64), nAcc + 8)

theorem refill_spec (acc nAcc byte : Nat) (h1 : nAcc ≤ 56) (ha : acc < 2 ^ nAcc) (hb : byte < 256) :
    refillImpl acc nAcc byte = (true, acc + byte * 2 ^ nAcc, nAcc + 8) ∧
      acc + byte * 2 ^ nAcc < 2 ^ (nAcc + 8) := by
  have hlt : acc + byte * 2 ^ nAcc < 2 ^ (nAcc + 8) := add_mul_lt acc byte nAcc 8 ha hb
  refine ⟨?_, hlt⟩
  have hu : 2 ^ (nAcc + 8) ≤ u64 := Nat.pow_le_pow_right (by decide) (by omega)
  have hsh : (byte <<< nAcc) % u64 = byte * 2 ^ nAcc := by
    rw [Nat.shiftLeft_eq]; exact Nat.mod_eq_of_lt (by omega)
  unfold refillImpl
  rw [if_neg (by omega), if_neg (by rw [ne_eq, shr_eq_zero_iff]; exact fun h => h ha), hsh,
    or_mul_eq_add acc byte nAcc ha]

/-- Reference for `peek_bits` (the same function as `Spec.peekRef` in the
Anneal proof). -/
def peekRef (acc n : Nat) : Nat := if n ≤ 32 then acc % 2 ^ n else 0

def consumeImpl (acc nAcc n : Nat) : Bool × Nat × Nat :=
  if n > 32 ∨ n > nAcc ∨ nAcc > 64 then (false, acc, nAcc)
  else (true, acc >>> n, nAcc - n)

theorem consume_spec (acc nAcc n : Nat) (h1 : n ≤ 32) (h2 : n ≤ nAcc) (h3 : nAcc ≤ 64)
    (ha : acc < 2 ^ nAcc) :
    consumeImpl acc nAcc n = (true, acc / 2 ^ n, nAcc - n) ∧ acc / 2 ^ n < 2 ^ (nAcc - n) ∧
      peekRef acc n + acc / 2 ^ n * 2 ^ n = acc := by
  refine ⟨?_, ?_, ?_⟩
  · unfold consumeImpl
    rw [if_neg (by omega), Nat.shiftRight_eq_div_pow]
  · rw [Nat.div_lt_iff_lt_mul (Nat.two_pow_pos _), ← Nat.pow_add, Nat.sub_add_cancel h2]
    exact ha
  · unfold peekRef
    rw [if_pos h1]
    exact Nat.mod_add_div' acc _

end KrapfliBits

#print axioms KrapfliBits.write_spec
#print axioms KrapfliBits.refill_spec
#print axioms KrapfliBits.consume_spec

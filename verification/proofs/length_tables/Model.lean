-- SPDX-License-Identifier: MIT
/-
Plain Lean 4 model of the insert-length, copy-length and block-count code
tables (crates/krapfli-verified/src/tables.rs, RFC 7932 sections 5 and 6),
with proofs.

MODEL ONLY: hand-written transcription of the Rust functions, not extracted
from the compiled code.

`encode` mirrors the Rust `*_encode` (range check, then the downward
`while code > 0 && BASE[code] > value` scan) and `decode` mirrors `*_decode`
(code range check, `extra >> EXTRA[c] != 0` check, `BASE[c] + extra`). The
generic theorems assume only that a table is contiguous
(`BASE[i+1] = BASE[i] + 2^EXTRA[i]`) and that the maximum value is
`BASE[n-1] + 2^EXTRA[n-1] - 1`; both facts are then checked for each of the
three RFC tables by `decide`. Results:

* `encode_decode`: every value in range encodes to a code whose extra bits fit
  in `EXTRA[code]` bits and decodes back to the value;
* `decode_encode`: every valid `(code, extra)` decodes to a value in range that
  encodes back to the same `(code, extra)`;
* the `*_max_lt` lemmas: every value and every `BASE[c] + extra` fits in `u32`,
  and `value - BASE[code]` never underflows (`encode_decode` gives
  `BASE[code] <= value`), so the Rust arithmetic cannot overflow.
-/

namespace KrapfliTables

structure Table where
  base : List Nat
  extra : List Nat
  n : Nat
  max : Nat

def Table.B (t : Table) (i : Nat) : Nat := t.base.getD i 0
def Table.X (t : Table) (i : Nat) : Nat := t.extra.getD i 0

/-- The Rust scan: start at `c`, step down while `BASE[c] > v` and `c > 0`. -/
def scan (t : Table) (v : Nat) : Nat → Nat
  | 0 => 0
  | c + 1 => if t.B (c + 1) > v then scan t v c else c + 1

def invalid : Nat := 2 ^ 32 - 1

def encode (t : Table) (v : Nat) : Nat × Nat × Nat :=
  if v < t.B 0 ∨ v > t.max then (invalid, 0, 0)
  else
    let c := scan t v (t.n - 1)
    (c, t.X c, v - t.B c)

def decode (t : Table) (c e : Nat) : Nat :=
  if c ≥ t.n then invalid
  else if e >>> t.X c ≠ 0 then invalid
  else t.B c + e

/-- Well-formed table: nonempty, contiguous, and `max` is the last value. -/
structure Table.WF (t : Table) : Prop where
  pos : 0 < t.n
  contig : ∀ i, i < t.n - 1 → t.B (i + 1) = t.B i + 2 ^ t.X i
  maxEq : t.max + 1 = t.B (t.n - 1) + 2 ^ t.X (t.n - 1)

theorem shr_eq_zero_iff (e k : Nat) : e >>> k = 0 ↔ e < 2 ^ k := by
  rw [Nat.shiftRight_eq_div_pow, Nat.div_eq_zero_iff]
  constructor
  · intro h; cases h with
    | inl h => exact absurd h (Nat.pos_iff_ne_zero.mp (Nat.two_pow_pos k))
    | inr h => exact h
  · intro h; exact Or.inr h

theorem mono_step {t : Table} (w : t.WF) (i j : Nat) (hij : i < j) (hj : j < t.n) :
    t.B i + 2 ^ t.X i ≤ t.B j := by
  induction j with
  | zero => omega
  | succ j ih =>
    rw [w.contig j (by omega)]
    cases Nat.lt_or_ge i j with
    | inl h => have := ih h (by omega); have := Nat.zero_le (2 ^ t.X j); omega
    | inr h =>
      have : i = j := by omega
      subst this; omega

theorem mono {t : Table} (w : t.WF) (i j : Nat) (hij : i ≤ j) (hj : j < t.n) : t.B i ≤ t.B j := by
  cases Nat.lt_or_ge i j with
  | inl h => have := mono_step w i j h hj; have := Nat.zero_le (2 ^ t.X i); omega
  | inr h => have : i = j := by omega
             subst this; exact Nat.le_refl _

/-- What the scan returns: the largest index `r <= c` with `BASE[r] <= v`. -/
theorem scan_spec (t : Table) (v : Nat) (h0 : t.B 0 ≤ v) (c : Nat) :
    scan t v c ≤ c ∧ t.B (scan t v c) ≤ v ∧ ∀ j, scan t v c < j → j ≤ c → v < t.B j := by
  induction c with
  | zero => exact ⟨Nat.le_refl _, h0, fun j h1 h2 => absurd h1 (by omega)⟩
  | succ c ih =>
    unfold scan
    split
    · rename_i hgt
      obtain ⟨h1, h2, h3⟩ := ih
      refine ⟨by omega, h2, fun j hj1 hj2 => ?_⟩
      cases Nat.lt_or_ge j (c + 1) with
      | inl h => exact h3 j hj1 (by omega)
      | inr h => have : j = c + 1 := by omega
                 subst this; exact hgt
    · rename_i hle
      exact ⟨Nat.le_refl _, by omega, fun j h1 h2 => absurd h1 (by omega)⟩

/-- Encode then decode: every in-range value round-trips, and the extra bits
fit the field width. -/
theorem encode_decode (t : Table) (w : t.WF) (v : Nat) (hlo : t.B 0 ≤ v) (hhi : v ≤ t.max) :
    let r := encode t v
    r.1 < t.n ∧ r.2.1 = t.X r.1 ∧ t.B r.1 ≤ v ∧ r.2.2 < 2 ^ r.2.1 ∧
      decode t r.1 r.2.2 = v := by
  have hne : ¬ (v < t.B 0 ∨ v > t.max) := by omega
  simp only [encode, hne, if_false]
  obtain ⟨h1, h2, h3⟩ := scan_spec t v hlo (t.n - 1)
  have hn := w.pos
  generalize hr : scan t v (t.n - 1) = r at h1 h2 h3
  have hfit : v - t.B r < 2 ^ t.X r := by
    cases Nat.lt_or_ge r (t.n - 1) with
    | inl hlt =>
      have := h3 (r + 1) (by omega) (by omega)
      rw [w.contig r (by omega)] at this
      omega
    | inr hge =>
      have : r = t.n - 1 := by omega
      subst this
      have := w.maxEq
      omega
  refine ⟨by omega, trivial, h2, hfit, ?_⟩
  unfold decode
  rw [if_neg (by omega), if_neg (by rw [ne_eq, Classical.not_not, shr_eq_zero_iff]; exact hfit)]
  omega

/-- Decode then encode: every valid `(code, extra)` pair round-trips. -/
theorem decode_encode (t : Table) (w : t.WF) (c e : Nat) (hc : c < t.n) (he : e < 2 ^ t.X c) :
    t.B 0 ≤ decode t c e ∧ decode t c e ≤ t.max ∧ encode t (decode t c e) = (c, t.X c, e) := by
  have hd : decode t c e = t.B c + e := by
    unfold decode
    rw [if_neg (by omega), if_neg (by rw [ne_eq, Classical.not_not, shr_eq_zero_iff]; exact he)]
  rw [hd]
  have hlo : t.B 0 ≤ t.B c + e := Nat.le_trans (mono w 0 c (Nat.zero_le _) hc) (Nat.le_add_right _ _)
  have hhi : t.B c + e ≤ t.max := by
    cases Nat.lt_or_ge c (t.n - 1) with
    | inl hlt =>
      have h1 := mono_step w c (t.n - 1) hlt (by omega)
      have h2 := w.maxEq
      have h3 : 1 ≤ 2 ^ t.X (t.n - 1) := Nat.one_le_two_pow
      omega
    | inr hge =>
      have : c = t.n - 1 := by omega
      subst this
      have := w.maxEq
      omega
  refine ⟨hlo, hhi, ?_⟩
  have hne : ¬ (t.B c + e < t.B 0 ∨ t.B c + e > t.max) := by omega
  simp only [encode, hne, if_false]
  obtain ⟨h1, h2, h3⟩ := scan_spec t (t.B c + e) hlo (t.n - 1)
  generalize hr : scan t (t.B c + e) (t.n - 1) = r at h1 h2 h3
  have hrc : r = c := by
    cases Nat.lt_trichotomy r c with
    | inl hlt => have := h3 c hlt (by omega); omega
    | inr h =>
      cases h with
      | inl h => exact h
      | inr hgt =>
        have := mono_step w c r hgt (by omega)
        omega
  subst hrc
  simp only [Nat.add_sub_cancel_left]

/-! ## The three RFC 7932 tables -/

def insertTable : Table where
  base := [0, 1, 2, 3, 4, 5, 6, 8, 10, 14, 18, 26, 34, 50, 66, 98,
           130, 194, 322, 578, 1090, 2114, 6210, 22594]
  extra := [0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5,
            6, 7, 8, 9, 10, 12, 14, 24]
  n := 24
  max := 22594 + 2 ^ 24 - 1

def copyTable : Table where
  base := [2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 14, 18, 22, 30, 38, 54,
           70, 102, 134, 198, 326, 582, 1094, 2118]
  extra := [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4,
            5, 5, 6, 7, 8, 9, 10, 24]
  n := 24
  max := 2118 + 2 ^ 24 - 1

def blockTable : Table where
  base := [1, 5, 9, 13, 17, 25, 33, 41, 49, 65, 81, 97, 113, 145, 177, 209,
           241, 305, 369, 497, 753, 1265, 2289, 4337, 8433, 16625]
  extra := [2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5,
            6, 6, 7, 8, 9, 10, 11, 12, 13, 24]
  n := 26
  max := 16625 + 2 ^ 24 - 1

set_option maxRecDepth 4096 in
theorem insertTable_wf : insertTable.WF :=
  ⟨by decide, by decide, by decide⟩
set_option maxRecDepth 4096 in
theorem copyTable_wf : copyTable.WF :=
  ⟨by decide, by decide, by decide⟩
set_option maxRecDepth 4096 in
theorem blockTable_wf : blockTable.WF :=
  ⟨by decide, by decide, by decide⟩

/-- Every value of every table fits in `u32` below the `u32::MAX` sentinel. -/
theorem insert_max_lt : insertTable.max < invalid := by decide
theorem copy_max_lt : copyTable.max < invalid := by decide
theorem block_max_lt : blockTable.max < invalid := by decide

theorem insert_roundtrip (v : Nat) (h : v ≤ insertTable.max) :
    decode insertTable (encode insertTable v).1 (encode insertTable v).2.2 = v :=
  (encode_decode insertTable insertTable_wf v (Nat.zero_le _) h).2.2.2.2
theorem copy_roundtrip (v : Nat) (h1 : 2 ≤ v) (h : v ≤ copyTable.max) :
    decode copyTable (encode copyTable v).1 (encode copyTable v).2.2 = v :=
  (encode_decode copyTable copyTable_wf v h1 h).2.2.2.2
theorem block_roundtrip (v : Nat) (h1 : 1 ≤ v) (h : v ≤ blockTable.max) :
    decode blockTable (encode blockTable v).1 (encode blockTable v).2.2 = v :=
  (encode_decode blockTable blockTable_wf v h1 h).2.2.2.2

end KrapfliTables

#print axioms KrapfliTables.encode_decode
#print axioms KrapfliTables.decode_encode
#print axioms KrapfliTables.insertTable_wf
#print axioms KrapfliTables.copyTable_wf
#print axioms KrapfliTables.blockTable_wf
#print axioms KrapfliTables.insert_roundtrip
#print axioms KrapfliTables.copy_roundtrip
#print axioms KrapfliTables.block_roundtrip

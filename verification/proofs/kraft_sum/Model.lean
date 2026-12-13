-- SPDX-License-Identifier: MIT
/-
Plain Lean 4 model of `kraft::kraft_sum` and `kraft::is_complete_code`
(crates/krapfli-verified/src/kraft.rs), with proofs.

MODEL ONLY: this is a hand-written transcription of the Rust loop, not
extracted from the compiled code. It proves the algorithm is right; nothing
here links it to the Rust binary (no Anneal proof exists for this function).

`kraftImpl` mirrors the Rust code step by step, including the `u32`
arithmetic: every addition is reduced `mod 2^32`, so the theorem
`kraftImpl_eq_exact` shows that no wrap-around (and so no overflow panic
under `overflow-checks`) can happen for any input the function accepts.
-/

namespace KrapfliKraft

def maxLen : Nat := 15
def maxAlphabet : Nat := 704
def kraftInvalid : Nat := 2 ^ 32 - 1
def kraftOne : Nat := 2 ^ 15

/-- Exact Kraft sum scaled by `2^15`: `Σ_{l ≠ 0} 2^(15 - l)`. -/
def kraftExact : List Nat → Nat
  | [] => 0
  | l :: ls => (if l = 0 then 0 else 2 ^ (15 - l)) + kraftExact ls

/-- The Rust `while` loop over the slice, with `u32` wrapping addition. -/
def kraftLoop : List Nat → Nat → Nat
  | [], sum => sum
  | l :: ls, sum =>
    if l > maxLen then kraftInvalid
    else kraftLoop ls (if l ≠ 0 then (sum + 2 ^ (15 - l)) % 2 ^ 32 else sum)

/-- `kraft_sum`: reject slices longer than 704, then run the loop. -/
def kraftImpl (ls : List Nat) : Nat :=
  if ls.length > maxAlphabet then kraftInvalid else kraftLoop ls 0

/-- Valid input: at most 704 code lengths, each at most 15. -/
def Valid (ls : List Nat) : Prop := ls.length ≤ maxAlphabet ∧ ∀ l ∈ ls, l ≤ maxLen

theorem contrib_le (l : Nat) : (if l = 0 then 0 else 2 ^ (15 - l)) ≤ 2 ^ 14 := by
  split
  · exact Nat.zero_le _
  · exact Nat.pow_le_pow_right (by decide) (by omega)

/-- Each code length adds at most `2^14`. -/
theorem kraftExact_le (ls : List Nat) : kraftExact ls ≤ ls.length * 2 ^ 14 := by
  induction ls with
  | nil => exact Nat.zero_le _
  | cons l ls ih =>
    have := contrib_le l
    simp only [kraftExact, List.length_cons, Nat.succ_mul]
    omega

/-- The loop never wraps: with `k` elements left and a running sum of at most
`(704 - k) * 2^14`, the result is the exact sum. -/
theorem kraftLoop_eq (ls : List Nat) (sum : Nat) (hv : ∀ l ∈ ls, l ≤ maxLen)
    (hs : sum + ls.length * 2 ^ 14 ≤ maxAlphabet * 2 ^ 14) :
    kraftLoop ls sum = sum + kraftExact ls := by
  induction ls generalizing sum with
  | nil => simp [kraftLoop, kraftExact]
  | cons l ls ih =>
    have hl : l ≤ maxLen := hv l (List.mem_cons_self ..)
    have hv' : ∀ x ∈ ls, x ≤ maxLen := fun x hx => hv x (List.mem_cons_of_mem _ hx)
    have hc := contrib_le l
    simp only [List.length_cons] at hs
    have hnot : ¬ l > maxLen := by omega
    simp only [kraftLoop, kraftExact]
    rw [if_neg hnot]
    by_cases h0 : l = 0
    · have e1 : (if l ≠ 0 then (sum + 2 ^ (15 - l)) % 2 ^ 32 else sum) = sum := if_neg (fun h => h h0)
      have e2 : (if l = 0 then 0 else 2 ^ (15 - l)) = 0 := if_pos h0
      rw [e1, e2, Nat.zero_add]
      apply ih sum hv'
      rw [Nat.add_mul, Nat.one_mul] at hs
      unfold maxAlphabet at hs ⊢
      exact Nat.le_trans (Nat.add_le_add_left (Nat.le_add_right _ _) _) hs
    · have e1 : (if l ≠ 0 then (sum + 2 ^ (15 - l)) % 2 ^ 32 else sum) = (sum + 2 ^ (15 - l)) % 2 ^ 32 :=
        if_pos h0
      have e2 : (if l = 0 then 0 else 2 ^ (15 - l)) = 2 ^ (15 - l) := if_neg h0
      rw [e2] at hc
      rw [e1, e2]
      rw [Nat.add_mul, Nat.one_mul] at hs; unfold maxAlphabet at hs
      have hlt : sum + 2 ^ (15 - l) < 2 ^ 32 := by omega
      rw [Nat.mod_eq_of_lt hlt, ih _ hv' (by unfold maxAlphabet; omega)]
      omega

/-- Main theorem: on valid input `kraft_sum` returns the exact Kraft sum, the
sum is at most `704 * 2^14 < 2^32` (so it never equals the sentinel), and no
intermediate `u32` addition overflows. -/
theorem kraftImpl_eq_exact (ls : List Nat) (h : Valid ls) :
    kraftImpl ls = kraftExact ls ∧ kraftExact ls ≤ maxAlphabet * 2 ^ 14 ∧
      kraftExact ls < kraftInvalid := by
  obtain ⟨hlen, hv⟩ := h
  have hle := kraftExact_le ls
  have hb : kraftExact ls ≤ maxAlphabet * 2 ^ 14 :=
    Nat.le_trans hle (Nat.mul_le_mul_right _ hlen)
  refine ⟨?_, hb, ?_⟩
  · unfold kraftImpl
    rw [if_neg (by omega), kraftLoop_eq ls 0 hv (by
      rw [Nat.zero_add]; exact Nat.mul_le_mul_right _ hlen), Nat.zero_add]
  · unfold maxAlphabet at hb; unfold kraftInvalid
    have : (2 : Nat) ^ 14 = 16384 := by decide
    have : (2 : Nat) ^ 32 = 4294967296 := by decide
    omega

/-- Invalid input is reported: a slice longer than 704 or containing a length
above 15 yields the sentinel. -/
theorem kraftImpl_invalid_long (ls : List Nat) (h : ls.length > maxAlphabet) :
    kraftImpl ls = kraftInvalid := by
  unfold kraftImpl; rw [if_pos h]

theorem kraftLoop_invalid (ls : List Nat) (sum : Nat) (h : ∃ l ∈ ls, l > maxLen) :
    kraftLoop ls sum = kraftInvalid := by
  induction ls generalizing sum with
  | nil => obtain ⟨_, hm, _⟩ := h; cases hm
  | cons l ls ih =>
    simp only [kraftLoop]
    by_cases hl : l > maxLen
    · rw [if_pos hl]
    · rw [if_neg hl]
      apply ih
      obtain ⟨x, hx, hgt⟩ := h
      cases hx with
      | head => exact absurd hgt hl
      | tail _ hm => exact ⟨x, hm, hgt⟩

theorem kraftImpl_invalid_len (ls : List Nat) (h : ∃ l ∈ ls, l > maxLen) :
    kraftImpl ls = kraftInvalid := by
  unfold kraftImpl
  split
  · rfl
  · exact kraftLoop_invalid ls 0 h

/-- Number of used (nonzero) code lengths. -/
def used : List Nat → Nat
  | [] => 0
  | l :: ls => (if l = 0 then 0 else 1) + used ls

/-- `is_complete_code`: the Rust predicate. -/
def isCompleteImpl (ls : List Nat) (alphabetSize : Nat) : Bool :=
  ls.length == alphabetSize && ls.length ≤ maxAlphabet && used ls ≥ 2 &&
    kraftImpl ls == kraftOne

/-- The predicate means exactly: right length, every length at most 15, at
least two used symbols, and `Σ 2^-l = 1` (scaled by `2^15`). -/
theorem isComplete_iff (ls : List Nat) (n : Nat) :
    isCompleteImpl ls n = true ↔
      ls.length = n ∧ Valid ls ∧ used ls ≥ 2 ∧ kraftExact ls = kraftOne := by
  unfold isCompleteImpl
  simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq]
  constructor
  · rintro ⟨⟨⟨hn, hlen⟩, hu⟩, hk⟩
    have hv : ∀ l ∈ ls, l ≤ maxLen := by
      intro l hl
      cases Nat.decLe l maxLen with
      | isTrue h => exact h
      | isFalse h =>
        rw [kraftImpl_invalid_len ls ⟨l, hl, by omega⟩] at hk
        unfold kraftInvalid kraftOne at hk
        have : (2 : Nat) ^ 32 - 1 ≠ 2 ^ 15 := by decide
        exact absurd hk this
    have hval : Valid ls := ⟨hlen, hv⟩
    rw [(kraftImpl_eq_exact ls hval).1] at hk
    exact ⟨hn, hval, hu, hk⟩
  · rintro ⟨hn, hval, hu, hk⟩
    exact ⟨⟨⟨hn, hval.1⟩, hu⟩, by rw [(kraftImpl_eq_exact ls hval).1]; exact hk⟩

end KrapfliKraft

#print axioms KrapfliKraft.kraftImpl_eq_exact
#print axioms KrapfliKraft.kraftImpl_invalid_len
#print axioms KrapfliKraft.isComplete_iff

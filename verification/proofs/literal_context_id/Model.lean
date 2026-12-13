-- SPDX-License-Identifier: MIT
/-
Plain Lean 4 model of `context::literal_context_id`
(crates/krapfli-verified/src/context.rs), with proofs.

MODEL ONLY: hand-written transcription of the Rust function and of the RFC 7932
section 7.1 tables, not extracted from the compiled code. The tables below are
the same numbers as the Rust `LUT0`/`LUT1`/`LUT2` (the Rust test suite checks
the Rust function against krapfli's own tables for all 4 x 256 x 256 inputs).

Proven here, for every mode and every pair of bytes:
* the context id is below 64 (`ctx_lt_64`), without enumerating the 262144
  inputs: each branch is bounded structurally and each table is checked
  entry by entry with `decide`;
* in Signed mode the bitwise OR of the RFC formula is the exact sum
  `8 * Lut2[p1] + Lut2[p2]` (`signed_eq`), so the id determines both table
  values (in UTF8 mode it does not: `Lut0` also takes the values 1 to 3 for
  continuation bytes, so the OR there is genuinely an OR);
* `Lut2` is exactly the RFC's range description (`lut2_eq_rfc`);
* only the low two bits of `mode` matter (`ctx_mode_mod4`).
-/

namespace KrapfliContext

def lut0 : List Nat := [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 0, 0, 4, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    8, 12, 16, 12, 12, 20, 12, 16, 24, 28, 12, 12, 32, 12, 36, 12,
    44, 44, 44, 44, 44, 44, 44, 44, 44, 44, 32, 32, 24, 40, 28, 12,
    12, 48, 52, 52, 52, 48, 52, 52, 52, 48, 52, 52, 52, 52, 52, 48,
    52, 52, 52, 52, 52, 48, 52, 52, 52, 52, 52, 24, 12, 28, 12, 12,
    12, 56, 60, 60, 60, 56, 60, 60, 60, 56, 60, 60, 60, 60, 60, 56,
    60, 60, 60, 60, 60, 56, 60, 60, 60, 60, 60, 24, 12, 28, 12, 0,
    0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
    0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
    0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
    0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1, 0, 1,
    2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3,
    2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3,
    2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3,
    2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3, 2, 3]

def lut1 : List Nat := [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1,
    1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1,
    1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 1, 1, 1, 1, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]

def lut2 : List Nat := [
    0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
    5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
    5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 7]

/-- RFC 7932 section 7.1 context id. `p1` is the last byte, `p2` the one
before it. -/
def ctx (mode p1 p2 : Nat) : Nat :=
  let m := mode % 4
  if m = 0 then p1 &&& 0x3F
  else if m = 1 then p1 >>> 2
  else if m = 2 then lut0.getD p1 0 ||| lut1.getD p2 0
  else (lut2.getD p1 0 <<< 3) ||| lut2.getD p2 0

set_option maxRecDepth 4096 in
theorem lut0_lt64 : ∀ i, i < 256 → lut0.getD i 0 < 64 := by decide
set_option maxRecDepth 4096 in
theorem lut1_lt4 : ∀ i, i < 256 → lut1.getD i 0 < 4 := by decide
set_option maxRecDepth 4096 in
theorem lut2_lt8 : ∀ i, i < 256 → lut2.getD i 0 < 8 := by decide

/-- RFC 7932 section 7.1 describes `Lut2` by byte ranges. -/
def rfcLut2 (b : Nat) : Nat :=
  if b = 0 then 0 else if b < 16 then 1 else if b < 64 then 2 else if b < 128 then 3
  else if b < 192 then 4 else if b < 240 then 5 else if b < 255 then 6 else 7

set_option maxRecDepth 4096 in
theorem lut2_eq_rfc : ∀ i, i < 256 → lut2.getD i 0 = rfcLut2 i := by decide

theorem signed_eq (p1 p2 : Nat) (h2 : p2 < 256) :
    (lut2.getD p1 0 <<< 3) ||| lut2.getD p2 0 = 8 * lut2.getD p1 0 + lut2.getD p2 0 := by
  have hb := lut2_lt8 p2 h2
  rw [← Nat.shiftLeft_add_eq_or_of_lt (i := 3) hb, Nat.shiftLeft_eq, Nat.mul_comm]

theorem ctx_lt_64 (mode p1 p2 : Nat) (h1 : p1 < 256) (h2 : p2 < 256) : ctx mode p1 p2 < 64 := by
  unfold ctx
  dsimp only
  split
  · exact Nat.and_lt_two_pow (n := 6) p1 (by decide)
  · split
    · rw [Nat.shiftRight_eq_div_pow]
      show p1 / 4 < 64
      omega
    · split
      · exact Nat.or_lt_two_pow (n := 6) (lut0_lt64 p1 h1)
          (Nat.lt_trans (lut1_lt4 p2 h2) (by decide))
      · rw [signed_eq p1 p2 h2]
        have := lut2_lt8 p1 h1
        have := lut2_lt8 p2 h2
        omega

theorem ctx_mode_mod4 (mode p1 p2 : Nat) : ctx mode p1 p2 = ctx (mode % 4) p1 p2 := by
  unfold ctx
  rw [Nat.mod_mod]

end KrapfliContext

#print axioms KrapfliContext.ctx_lt_64
#print axioms KrapfliContext.signed_eq
#print axioms KrapfliContext.lut2_eq_rfc
#print axioms KrapfliContext.ctx_mode_mod4

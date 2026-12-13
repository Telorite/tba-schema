-- SPDX-License-Identifier: MIT
/- Abstract mathematical models for the exact-numeric and gate-accounting
rules implemented by the harnesses. These are draft vocabulary models in
the same sense as Evidence.lean/Contract.lean: they prove properties of
the stated models, not of the Rust/Python implementations directly.
The decimal value model avoids `Rat` (absent from Lean 4.19 core): a
decimal's value is the scaled pair (signed numerator, positive
denominator power of ten), and equality is cross-multiplication. -/
namespace TbaSchema

structure Dec where
  neg : Bool
  coeff : Nat
  exp : Int
deriving DecidableEq

def scaledPair (d : Dec) : Int × Nat :=
  let s : Int := if d.neg then -1 else 1
  match d.exp with
  | Int.ofNat n => (s * (d.coeff : Int) * (((10 ^ n) : Nat) : Int), 1)
  | Int.negSucc n => (s * (d.coeff : Int), 10 ^ (n + 1))

def valEq (a b : Dec) : Prop :=
  (scaledPair a).1 * ((scaledPair b).2 : Int) = (scaledPair b).1 * ((scaledPair a).2 : Int)

theorem decimal_zero_valEq (neg : Bool) (e : Int) : valEq ⟨neg, 0, e⟩ ⟨false, 0, 0⟩ := by
  cases neg <;> cases e <;> simp [valEq, scaledPair]

theorem decimal_value_step (neg : Bool) (c : Nat) (hc : c % 10 = 0) (e : Int) :
    valEq ⟨neg, c / 10, e + 1⟩ ⟨neg, c, e⟩ := by
  have hc10 : c = (c / 10) * 10 := by omega
  have hcR : (c : Int) = ((c / 10 : Nat) : Int) * 10 := by exact_mod_cast hc10
  have hpow : ∀ n : Nat, (((10 ^ (n + 1)) : Nat) : Int) = (((10 ^ n) : Nat) : Int) * 10 := by
    intro n
    rw [show (10 : Nat) ^ (n + 1) = (10 : Nat) ^ n * 10 from rfl]
    simp
  cases neg <;> cases e with
  | ofNat n =>
    have hexp : (Int.ofNat n) + 1 = Int.ofNat (n + 1) := rfl
    simp only [valEq, scaledPair, hexp, hpow]
    rw [hcR]
    simp [hpow, Int.mul_assoc, Int.mul_left_comm, Int.mul_comm, Int.neg_mul, Int.mul_neg]
  | negSucc n =>
    cases n with
    | zero =>
      have hexp : (Int.negSucc 0) + 1 = Int.ofNat 0 := rfl
      simp only [valEq, scaledPair, hexp]
      rw [hcR]
      simp [hpow, Int.mul_assoc, Int.mul_left_comm, Int.mul_comm, Int.neg_mul, Int.mul_neg]
    | succ m =>
      have hexp : (Int.negSucc (m + 1)) + 1 = Int.negSucc m := rfl
      simp only [valEq, scaledPair, hexp]
      rw [hcR, hpow m, hpow (m + 1)]
      simp [hpow, Int.mul_assoc, Int.mul_left_comm, Int.mul_comm, Int.neg_mul, Int.mul_neg]


theorem valEq_refl (a : Dec) : valEq a a := rfl

theorem valEq_trans {a b c : Dec} (hab : valEq a b) (hbc : valEq b c) : valEq a c := by
  have hb2 : ((scaledPair b).2 : Int) ≠ 0 := by
    cases b with
    | mk neg coeff exp =>
      cases exp with
      | ofNat n => simp [scaledPair]
      | negSucc n =>
        simp only [scaledPair]
        have hpos : (0 : Int) < (((10 ^ (n + 1)) : Nat) : Int) :=
          Int.ofNat_pos.mpr (Nat.pow_pos (by omega))
        omega
  unfold valEq at hab hbc ⊢
  apply Int.eq_of_mul_eq_mul_right hb2
  calc (scaledPair a).1 * ((scaledPair c).2 : Int) * ((scaledPair b).2 : Int)
      = ((scaledPair a).1 * ((scaledPair b).2 : Int)) * ((scaledPair c).2 : Int) := by
        rw [Int.mul_right_comm]
    _ = (((scaledPair b).1 * ((scaledPair a).2 : Int)) * ((scaledPair c).2 : Int)) := by rw [hab]
    _ = ((scaledPair b).1 * ((scaledPair c).2 : Int)) * ((scaledPair a).2 : Int) := by
        rw [Int.mul_right_comm]
    _ = (((scaledPair c).1 * ((scaledPair b).2 : Int)) * ((scaledPair a).2 : Int)) := by rw [hbc]
    _ = ((scaledPair c).1 * ((scaledPair a).2 : Int)) * ((scaledPair b).2 : Int) := by
        rw [Int.mul_right_comm]

def normalizeFuel : Nat → Dec → Dec
  | 0, d => d
  | fuel + 1, d =>
    if d.coeff = 0 then ⟨false, 0, 0⟩
    else if d.coeff % 10 = 0 then normalizeFuel fuel ⟨d.neg, d.coeff / 10, d.exp + 1⟩
    else d

def normalizeDec (d : Dec) : Dec :=
  if d.coeff = 0 then ⟨false, 0, 0⟩ else normalizeFuel d.coeff d

theorem decimal_normalize_zero (neg : Bool) (e : Int) :
    normalizeDec ⟨neg, 0, e⟩ = ⟨false, 0, 0⟩ := by
  simp [normalizeDec]

theorem decValEq_normalizeFuel (fuel : Nat) (d : Dec) (h : d.coeff ≤ fuel) :
    valEq (normalizeFuel fuel d) d := by
  induction fuel generalizing d with
  | zero =>
    simp only [normalizeFuel]
    exact valEq_refl d
  | succ fuel ih =>
    by_cases h0 : d.coeff = 0
    · have h1 : normalizeFuel (fuel + 1) d = ⟨false, 0, 0⟩ := by
        simp [normalizeFuel, h0]
      rw [h1]
      cases d with
      | mk neg coeff exp =>
        simp only [] at h0
        subst h0
        exact (decimal_zero_valEq neg exp).symm
    · by_cases h10 : d.coeff % 10 = 0
      · have hle : d.coeff / 10 ≤ fuel := by omega
        have h1 : normalizeFuel (fuel + 1) d = normalizeFuel fuel ⟨d.neg, d.coeff / 10, d.exp + 1⟩ := by
          simp [normalizeFuel, h0, h10]
        rw [h1]
        exact valEq_trans (ih _ hle) (decimal_value_step d.neg d.coeff h10 d.exp)
      · have h1 : normalizeFuel (fuel + 1) d = d := by
          simp [normalizeFuel, h0, h10]
        rw [h1]
        exact valEq_refl d

theorem decimal_normalize_preserves_valEq (d : Dec) : valEq (normalizeDec d) d := by
  by_cases h0 : d.coeff = 0
  · have h1 : normalizeDec d = ⟨false, 0, 0⟩ := by simp [normalizeDec, h0]
    rw [h1]
    cases d with
    | mk neg coeff exp =>
      simp only [] at h0
      subst h0
      exact (decimal_zero_valEq neg exp).symm
  · have h1 : normalizeDec d = normalizeFuel d.coeff d := by simp [normalizeDec, h0]
    rw [h1]
    exact decValEq_normalizeFuel d.coeff d (by omega)

theorem normalizeFuel_coeff_irreducible (fuel : Nat) (d : Dec) (h : d.coeff ≤ fuel) :
    (normalizeFuel fuel d).coeff = 0 ∨ ¬ (10 ∣ (normalizeFuel fuel d).coeff) := by
  induction fuel generalizing d with
  | zero =>
    have hc : d.coeff = 0 := by omega
    left
    simp [normalizeFuel, hc]
  | succ fuel ih =>
    by_cases h0 : d.coeff = 0
    · left
      have h1 : normalizeFuel (fuel + 1) d = ⟨false, 0, 0⟩ := by
        simp [normalizeFuel, h0]
      rw [h1]
    · by_cases h10 : d.coeff % 10 = 0
      · have hle : d.coeff / 10 ≤ fuel := by omega
        have h1 : normalizeFuel (fuel + 1) d = normalizeFuel fuel ⟨d.neg, d.coeff / 10, d.exp + 1⟩ := by
          simp [normalizeFuel, h0, h10]
        rw [h1]
        exact ih _ hle
      · right
        have h1 : normalizeFuel (fuel + 1) d = d := by
          simp [normalizeFuel, h0, h10]
        rw [h1]
        intro hdvd
        exact h10 (Nat.dvd_iff_mod_eq_zero.mp hdvd)

theorem decimal_normalize_coeff_irreducible (d : Dec) :
    (normalizeDec d).coeff = 0 ∨ ¬ (10 ∣ (normalizeDec d).coeff) := by
  by_cases h0 : d.coeff = 0
  · left
    have h1 : normalizeDec d = ⟨false, 0, 0⟩ := by simp [normalizeDec, h0]
    rw [h1]
  · have h1 : normalizeDec d = normalizeFuel d.coeff d := by simp [normalizeDec, h0]
    rw [h1]
    exact normalizeFuel_coeff_irreducible d.coeff d (by omega)

theorem valEq_symm {a b : Dec} (hab : valEq a b) : valEq b a := hab.symm

theorem normalizeFuel_of_irreducible (fuel : Nat) (d : Dec) (h0 : d.coeff ≠ 0)
    (h10 : ¬ (10 ∣ d.coeff)) : normalizeFuel fuel d = d := by
  cases fuel with
  | zero => rfl
  | succ fuel =>
    have hmod : d.coeff % 10 ≠ 0 := fun hm => h10 (Nat.dvd_iff_mod_eq_zero.mpr hm)
    simp [normalizeFuel, h0, hmod]

theorem normalizeFuel_succ_coeff_zero_canonical (fuel : Nat) (d : Dec) :
    (normalizeFuel (fuel + 1) d).coeff = 0 →
      normalizeFuel (fuel + 1) d = ⟨false, 0, 0⟩ := by
  induction fuel generalizing d with
  | zero =>
    intro h
    by_cases h0 : d.coeff = 0
    · simp [normalizeFuel, h0]
    · by_cases h10 : d.coeff % 10 = 0
      · exfalso
        simp only [normalizeFuel, h0, h10, if_false, if_true] at h
        omega
      · exfalso
        simp [normalizeFuel, h0, h10] at h
  | succ fuel ih =>
    intro h
    by_cases h0 : d.coeff = 0
    · simp [normalizeFuel, h0]
    · by_cases h10 : d.coeff % 10 = 0
      · have h1 : normalizeFuel (fuel + 1 + 1) d =
            normalizeFuel (fuel + 1) ⟨d.neg, d.coeff / 10, d.exp + 1⟩ := by
          simp [normalizeFuel, h0, h10]
        rw [h1] at h ⊢
        exact ih _ h
      · exfalso
        simp [normalizeFuel, h0, h10] at h

theorem decimal_normalize_idempotent (d : Dec) :
    normalizeDec (normalizeDec d) = normalizeDec d := by
  by_cases h0 : d.coeff = 0
  · have h1 : normalizeDec d = ⟨false, 0, 0⟩ := by simp [normalizeDec, h0]
    rw [h1]
    exact decimal_normalize_zero false 0
  · have h1 : normalizeDec d = normalizeFuel d.coeff d := by simp [normalizeDec, h0]
    rw [h1]
    rcases normalizeFuel_coeff_irreducible d.coeff d (by omega) with hc | hc
    · obtain ⟨k, hk⟩ : ∃ k, d.coeff = k + 1 := ⟨d.coeff - 1, by omega⟩
      rw [hk] at hc
      have hcan := normalizeFuel_succ_coeff_zero_canonical k d hc
      rw [← hk] at hcan
      rw [hcan]
      exact decimal_normalize_zero false 0
    · have hd0 : (normalizeFuel d.coeff d).coeff ≠ 0 := by
        intro hz
        exact hc (by rw [hz]; simp)
      have h2 : normalizeDec (normalizeFuel d.coeff d) =
          normalizeFuel (normalizeFuel d.coeff d).coeff (normalizeFuel d.coeff d) := by
        simp [normalizeDec, hd0]
      rw [h2]
      exact normalizeFuel_of_irreducible _ _ hd0 hc

theorem coeff_zero_of_valEq_zero {d : Dec} (h : valEq d ⟨false, 0, 0⟩) :
    d.coeff = 0 := by
  cases d with
  | mk neg coeff exp =>
    cases neg <;> cases exp with
    | ofNat n =>
      simp only [valEq, scaledPair] at h
      have hpowpos : (0 : Int) < ((10 ^ n : Nat) : Int) :=
        Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))
      have hpow : ((10 ^ n : Nat) : Int) ≠ 0 := by omega
      simp at h
      rcases Int.mul_eq_zero.mp h with h1 | h1
      · have hc0 : (coeff : Int) = 0 := by simpa using h1
        show coeff = 0
        exact_mod_cast hc0
      · exact absurd h1 hpow
    | negSucc n =>
      simp only [valEq, scaledPair] at h
      simp at h
      have hc0 : (coeff : Int) = 0 := by simpa using h
      show coeff = 0
      exact_mod_cast hc0

theorem valEq_zero_iff_coeff_zero {d : Dec} :
    valEq d ⟨false, 0, 0⟩ ↔ d.coeff = 0 := by
  constructor
  · exact coeff_zero_of_valEq_zero
  · intro h0
    cases d with
    | mk neg coeff exp =>
      simp only [] at h0
      subst h0
      exact decimal_zero_valEq neg exp

theorem normalizeFuel_coeff_zero {fuel : Nat} {d : Dec}
    (h : (normalizeFuel fuel d).coeff = 0) : d.coeff = 0 := by
  induction fuel generalizing d with
  | zero =>
    simpa [normalizeFuel] using h
  | succ fuel ih =>
    by_cases h0 : d.coeff = 0
    · exact h0
    · by_cases h10 : d.coeff % 10 = 0
      · have h1 : normalizeFuel (fuel + 1) d =
            normalizeFuel fuel ⟨d.neg, d.coeff / 10, d.exp + 1⟩ := by
          simp [normalizeFuel, h0, h10]
        rw [h1] at h
        have hdiv : d.coeff / 10 = 0 := ih h
        omega
      · exfalso
        simp [normalizeFuel, h0, h10] at h

theorem normalizeDec_eq_zero_iff {d : Dec} :
    normalizeDec d = ⟨false, 0, 0⟩ ↔ d.coeff = 0 := by
  constructor
  · intro h
    have hc : (normalizeDec d).coeff = 0 := by rw [h]
    by_cases h0 : d.coeff = 0
    · exact h0
    · have h1 : normalizeDec d = normalizeFuel d.coeff d := by
        simp [normalizeDec, h0]
      rw [h1] at hc
      exact normalizeFuel_coeff_zero hc
  · intro h0
    cases d with
    | mk neg coeff exp =>
      simp only [] at h0
      subst h0
      exact decimal_normalize_zero neg exp

theorem isNormalized_coeff_irreducible {d : Dec} (h : normalizeDec d = d) :
    d.coeff = 0 ∨ ¬ (10 ∣ d.coeff) := by
  have := decimal_normalize_coeff_irreducible d
  rwa [h] at this

theorem normalized_eq_zero_of_coeff_zero {d : Dec} (h : normalizeDec d = d)
    (h0 : d.coeff = 0) : d = ⟨false, 0, 0⟩ := by
  have hz : normalizeDec d = ⟨false, 0, 0⟩ :=
    (normalizeDec_eq_zero_iff).mpr h0
  rw [h] at hz
  exact hz

theorem zero_case_uniqueness {a b : Dec} (hab : valEq a b)
    (ha : normalizeDec a = a) (h0 : a.coeff = 0) : b.coeff = 0 := by
  have haz : a = ⟨false, 0, 0⟩ := normalized_eq_zero_of_coeff_zero ha h0
  rw [haz] at hab
  exact (valEq_zero_iff_coeff_zero).mp hab.symm

def numPow (d : Dec) : Nat :=
  match d.exp with
  | Int.ofNat n => n
  | Int.negSucc _ => 0

def denPow (d : Dec) : Nat :=
  match d.exp with
  | Int.ofNat _ => 0
  | Int.negSucc n => n + 1

theorem scaledPair_num_den (d : Dec) :
    scaledPair d =
      ((if d.neg then -1 else 1) * (d.coeff : Int) *
        ((10 ^ numPow d : Nat) : Int), 10 ^ denPow d) := by
  cases d with
  | mk neg coeff exp =>
    cases exp <;> simp [scaledPair, numPow, denPow]

theorem valEq_nat_eq {a b : Dec} (h : valEq a b) :
    a.coeff * 10 ^ (numPow a + denPow b) =
      b.coeff * 10 ^ (numPow b + denPow a) := by
  have habs : (scaledPair a).1.natAbs * (scaledPair b).2 =
      (scaledPair b).1.natAbs * (scaledPair a).2 := by
    have h2 := congrArg Int.natAbs h
    simp only [Int.natAbs_mul] at h2
    simpa using h2
  rw [scaledPair_num_den, scaledPair_num_den] at habs
  simp only [Int.natAbs_mul, Int.natAbs_neg, Int.natAbs_one,
    Int.natAbs_ofNat] at habs
  cases ha : a.neg <;> cases hb : b.neg <;> simp [ha, hb] at habs <;>
    rw [Nat.pow_add, Nat.pow_add] <;>
    simp only [Nat.mul_assoc] at habs ⊢ <;> exact habs

theorem exp_eq_of_numDen_eq {a b : Dec}
    (h : numPow a + denPow b = numPow b + denPow a) : a.exp = b.exp := by
  cases a with
  | mk aneg ac ae =>
    cases b with
    | mk bneg bc be =>
      cases ae <;> cases be <;> simp [numPow, denPow] at h ⊢ <;> omega

theorem neg_eq_of_valEq_of_coeff_ne_zero {a b : Dec} (h : valEq a b)
    (ha : a.coeff ≠ 0) (hb : b.coeff ≠ 0) : a.neg = b.neg := by
  have pa : (0 : Int) < (a.coeff : Int) * ((10 ^ numPow a : Nat) : Int) :=
    Int.mul_pos (Int.ofNat_pos.mpr (Nat.pos_of_ne_zero ha))
      (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
  have pb : (0 : Int) < (b.coeff : Int) * ((10 ^ numPow b : Nat) : Int) :=
    Int.mul_pos (Int.ofNat_pos.mpr (Nat.pos_of_ne_zero hb))
      (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
  have hdb : (0 : Int) < ((10 ^ denPow b : Nat) : Int) :=
    Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))
  have hda : (0 : Int) < ((10 ^ denPow a : Nat) : Int) :=
    Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))
  unfold valEq at h
  rw [scaledPair_num_den, scaledPair_num_den] at h
  cases ha2 : a.neg <;> cases hb2 : b.neg
  · simp [ha2, hb2]
  · exfalso
    simp [ha2, hb2] at h
    rw [Int.neg_mul, Int.neg_mul] at h
    have hL : (0 : Int) < ((a.coeff : Int) * ((10 ^ numPow a : Nat) : Int)) *
        ((10 ^ denPow b : Nat) : Int) := Int.mul_pos pa hdb
    have hR : (0 : Int) < ((b.coeff : Int) * ((10 ^ numPow b : Nat) : Int)) *
        ((10 ^ denPow a : Nat) : Int) := Int.mul_pos pb hda
    omega
  · exfalso
    simp [ha2, hb2] at h
    rw [Int.neg_mul, Int.neg_mul] at h
    have hL : (0 : Int) < ((a.coeff : Int) * ((10 ^ numPow a : Nat) : Int)) *
        ((10 ^ denPow b : Nat) : Int) := Int.mul_pos pa hdb
    have hR : (0 : Int) < ((b.coeff : Int) * ((10 ^ numPow b : Nat) : Int)) *
        ((10 ^ denPow a : Nat) : Int) := Int.mul_pos pb hda
    omega
  · simp [ha2, hb2]

/-- Pointwise decimal multiplication (coefficients multiply, exponents
add, signs xor). Draft model only. -/
def mulDec (a b : Dec) : Dec :=
  ⟨a.neg != b.neg, a.coeff * b.coeff, a.exp + b.exp⟩

theorem numPow_eq_toNat (d : Dec) : numPow d = d.exp.toNat := by
  cases d with
  | mk neg coeff exp => cases exp <;> rfl

theorem denPow_eq_toNat_neg (d : Dec) : denPow d = (-d.exp).toNat := by
  cases d with
  | mk neg coeff exp =>
    cases exp with
    | ofNat n => cases n <;> rfl
    | negSucc n => rfl

theorem numPow_mulDec {a b : Dec} :
    numPow (mulDec a b) =
      (numPow a + numPow b) - (denPow a + denPow b) := by
  simp only [mulDec, numPow_eq_toNat, denPow_eq_toNat_neg]
  omega

theorem denPow_mulDec {a b : Dec} :
    denPow (mulDec a b) =
      (denPow a + denPow b) - (numPow a + numPow b) := by
  simp only [mulDec, numPow_eq_toNat, denPow_eq_toNat_neg]
  omega

theorem coeff_ne_zero_of_mulDec_coeff_ne_zero {a b : Dec}
    (h : a.coeff * b.coeff ≠ 0) : a.coeff ≠ 0 ∧ b.coeff ≠ 0 := by
  constructor
  · intro hz
    exact h (by rw [hz]; exact Nat.zero_mul _)
  · intro hz
    exact h (by rw [hz]; exact Nat.mul_zero _)

theorem coeff_ne_zero_of_valEq {a a' : Dec} (h : valEq a a')
    (ha : a.coeff ≠ 0) : a'.coeff ≠ 0 := by
  intro hz
  apply ha
  have hz1 : valEq a' ⟨false, 0, 0⟩ := (valEq_zero_iff_coeff_zero).mpr hz
  exact coeff_zero_of_valEq_zero (valEq_trans h hz1)

theorem coeff_eq_zero_of_valEq {a a' : Dec} (h : valEq a a')
    (ha : a.coeff = 0) : a'.coeff = 0 := by
  have hz1 : valEq a' ⟨false, 0, 0⟩ :=
    valEq_trans (valEq_symm h) ((valEq_zero_iff_coeff_zero).mpr ha)
  exact coeff_zero_of_valEq_zero hz1

theorem valEq_mulDec_congr {a a' b b' : Dec}
    (ha : valEq a a') (hb : valEq b b') :
    valEq (mulDec a b) (mulDec a' b') := by
  by_cases hz : a.coeff * b.coeff = 0
  · have h0 : (mulDec a b).coeff = 0 := hz
    have h0' : (mulDec a' b').coeff = 0 := by
      show a'.coeff * b'.coeff = 0
      rcases Nat.mul_eq_zero.mp hz with hca | hcb
      · rw [coeff_eq_zero_of_valEq ha hca, Nat.zero_mul]
      · rw [coeff_eq_zero_of_valEq hb hcb, Nat.mul_zero]
    exact valEq_trans ((valEq_zero_iff_coeff_zero).mpr h0)
      (valEq_symm ((valEq_zero_iff_coeff_zero).mpr h0'))
  · obtain ⟨hca, hcb⟩ := coeff_ne_zero_of_mulDec_coeff_ne_zero hz
    have hca' : a'.coeff ≠ 0 := coeff_ne_zero_of_valEq ha hca
    have hcb' : b'.coeff ≠ 0 := coeff_ne_zero_of_valEq hb hcb
    have hna := valEq_nat_eq ha
    have hnb := valEq_nat_eq hb
    have hM : (a.coeff * b.coeff) *
          10 ^ ((numPow a + denPow a') + (numPow b + denPow b')) =
        (a'.coeff * b'.coeff) *
          10 ^ ((numPow a' + denPow a) + (numPow b' + denPow b)) := by
      calc (a.coeff * b.coeff) *
              10 ^ ((numPow a + denPow a') + (numPow b + denPow b')) =
            (a.coeff * 10 ^ (numPow a + denPow a')) *
              (b.coeff * 10 ^ (numPow b + denPow b')) := by
            rw [Nat.pow_add]; ac_rfl
        _ = (a'.coeff * 10 ^ (numPow a' + denPow a)) *
              (b'.coeff * 10 ^ (numPow b' + denPow b)) := by
            rw [hna, hnb]
        _ = (a'.coeff * b'.coeff) *
              10 ^ ((numPow a' + denPow a) + (numPow b' + denPow b)) := by
            rw [Nat.pow_add 10 (numPow a' + denPow a) (numPow b' + denPow b)]; ac_rfl
    have hNat : (a.coeff * b.coeff) *
          10 ^ (numPow (mulDec a b) + denPow (mulDec a' b')) =
        (a'.coeff * b'.coeff) *
          10 ^ (numPow (mulDec a' b') + denPow (mulDec a b)) := by
      simp only [numPow_mulDec, denPow_mulDec] at *
      rcases (show ((numPow a + numPow b) - (denPow a + denPow b) +
            ((denPow a' + denPow b') - (numPow a' + numPow b'))) ≤
          ((numPow a' + numPow b') - (denPow a' + denPow b') +
            ((denPow a + denPow b) - (numPow a + numPow b))) ∨
          ((numPow a' + numPow b') - (denPow a' + denPow b') +
            ((denPow a + denPow b) - (numPow a + numPow b))) ≤
          ((numPow a + numPow b) - (denPow a + denPow b) +
            ((denPow a' + denPow b') - (numPow a' + numPow b'))) by omega) with hle | hle
      · obtain ⟨k, hk⟩ : ∃ k, (numPow a' + numPow b') - (denPow a' + denPow b') +
              ((denPow a + denPow b) - (numPow a + numPow b)) =
            ((numPow a + numPow b) - (denPow a + denPow b) +
              ((denPow a' + denPow b') - (numPow a' + numPow b'))) + k :=
          ⟨((numPow a' + numPow b') - (denPow a' + denPow b') +
              ((denPow a + denPow b) - (numPow a + numPow b))) -
            ((numPow a + numPow b) - (denPow a + denPow b) +
              ((denPow a' + denPow b') - (numPow a' + numPow b'))), by omega⟩
        have hkF : (numPow a' + denPow a) + (numPow b' + denPow b) =
            ((numPow a + denPow a') + (numPow b + denPow b')) + k := by
          omega
        have hP : a.coeff * b.coeff = (a'.coeff * b'.coeff) * 10 ^ k := by
          have key : (a.coeff * b.coeff) *
                10 ^ ((numPow a + denPow a') + (numPow b + denPow b')) =
              ((a'.coeff * b'.coeff) * 10 ^ k) *
                10 ^ ((numPow a + denPow a') + (numPow b + denPow b')) := by
            calc (a.coeff * b.coeff) *
                    10 ^ ((numPow a + denPow a') + (numPow b + denPow b')) =
                  (a'.coeff * b'.coeff) *
                    10 ^ (((numPow a + denPow a') + (numPow b + denPow b')) + k) := by
                      rw [← hkF]; exact hM
              _ = ((a'.coeff * b'.coeff) * 10 ^ k) *
                    10 ^ ((numPow a + denPow a') + (numPow b + denPow b')) := by
                      rw [Nat.pow_add]; ac_rfl
          exact Nat.mul_right_cancel
            (Nat.pow_pos (show (0 : Nat) < 10 by omega)) key
        calc (a.coeff * b.coeff) *
              10 ^ ((numPow a + numPow b) - (denPow a + denPow b) +
                ((denPow a' + denPow b') - (numPow a' + numPow b'))) =
            ((a'.coeff * b'.coeff) * 10 ^ k) *
              10 ^ ((numPow a + numPow b) - (denPow a + denPow b) +
                ((denPow a' + denPow b') - (numPow a' + numPow b'))) := by
              rw [hP]
          _ = (a'.coeff * b'.coeff) *
              10 ^ ((numPow a' + numPow b') - (denPow a' + denPow b') +
                ((denPow a + denPow b) - (numPow a + numPow b))) := by
              rw [hk, Nat.pow_add 10 ((numPow a + numPow b) - (denPow a + denPow b) + ((denPow a' + denPow b') - (numPow a' + numPow b'))) k]; ac_rfl
      · obtain ⟨k, hk⟩ : ∃ k, (numPow a + numPow b) - (denPow a + denPow b) +
              ((denPow a' + denPow b') - (numPow a' + numPow b')) =
            ((numPow a' + numPow b') - (denPow a' + denPow b') +
              ((denPow a + denPow b) - (numPow a + numPow b))) + k :=
          ⟨((numPow a + numPow b) - (denPow a + denPow b) +
              ((denPow a' + denPow b') - (numPow a' + numPow b'))) -
            ((numPow a' + numPow b') - (denPow a' + denPow b') +
              ((denPow a + denPow b) - (numPow a + numPow b))), by omega⟩
        have hkF : (numPow a + denPow a') + (numPow b + denPow b') =
            ((numPow a' + denPow a) + (numPow b' + denPow b)) + k := by
          omega
        have hP : a'.coeff * b'.coeff = (a.coeff * b.coeff) * 10 ^ k := by
          have key : (a'.coeff * b'.coeff) *
                10 ^ ((numPow a' + denPow a) + (numPow b' + denPow b)) =
              ((a.coeff * b.coeff) * 10 ^ k) *
                10 ^ ((numPow a' + denPow a) + (numPow b' + denPow b)) := by
            calc (a'.coeff * b'.coeff) *
                    10 ^ ((numPow a' + denPow a) + (numPow b' + denPow b)) =
                  (a.coeff * b.coeff) *
                    10 ^ (((numPow a' + denPow a) + (numPow b' + denPow b)) + k) := by
                      rw [← hkF]; exact hM.symm
              _ = ((a.coeff * b.coeff) * 10 ^ k) *
                    10 ^ ((numPow a' + denPow a) + (numPow b' + denPow b)) := by
                      rw [Nat.pow_add]; ac_rfl
          exact Nat.mul_right_cancel
            (Nat.pow_pos (show (0 : Nat) < 10 by omega)) key
        calc (a.coeff * b.coeff) *
              10 ^ ((numPow a + numPow b) - (denPow a + denPow b) +
                ((denPow a' + denPow b') - (numPow a' + numPow b'))) =
            (a.coeff * b.coeff) *
              10 ^ (((numPow a' + numPow b') - (denPow a' + denPow b') +
                ((denPow a + denPow b) - (numPow a + numPow b))) + k) := by
              rw [hk]
          _ = ((a.coeff * b.coeff) * 10 ^ k) *
              10 ^ ((numPow a' + numPow b') - (denPow a' + denPow b') +
                ((denPow a + denPow b) - (numPow a + numPow b))) := by
              rw [Nat.pow_add]; ac_rfl
          _ = (a'.coeff * b'.coeff) *
              10 ^ ((numPow a' + numPow b') - (denPow a' + denPow b') +
                ((denPow a + denPow b) - (numPow a + numPow b))) := by
              rw [← hP]
    have hsign : (mulDec a b).neg = (mulDec a' b').neg := by
      show (a.neg != b.neg) = (a'.neg != b'.neg)
      rw [neg_eq_of_valEq_of_coeff_ne_zero ha hca hca',
        neg_eq_of_valEq_of_coeff_ne_zero hb hcb hcb']
    rw [Nat.pow_add, Nat.pow_add] at hNat
    have hInt : ((a.coeff : Int) * (b.coeff : Int)) *
          (((10 ^ numPow (mulDec a b) : Nat) : Int) *
            ((10 ^ denPow (mulDec a' b') : Nat) : Int)) =
        ((a'.coeff : Int) * (b'.coeff : Int)) *
          (((10 ^ numPow (mulDec a' b') : Nat) : Int) *
            ((10 ^ denPow (mulDec a b) : Nat) : Int)) := by
      have hcast := congrArg (fun n : Nat => (n : Int)) hNat
      simpa only [Int.ofNat_mul] using hcast
    unfold valEq
    rw [scaledPair_num_den, scaledPair_num_den, hsign]
    simp only [mulDec, Int.ofNat_mul]
    calc ((if (mulDec a' b').neg then (-1 : Int) else 1) *
            ((a.coeff : Int) * (b.coeff : Int)) *
            ((10 ^ numPow (mulDec a b) : Nat) : Int)) *
          ((10 ^ denPow (mulDec a' b') : Nat) : Int) =
        (if (mulDec a' b').neg then (-1 : Int) else 1) *
          (((a.coeff : Int) * (b.coeff : Int)) *
            (((10 ^ numPow (mulDec a b) : Nat) : Int) *
              ((10 ^ denPow (mulDec a' b') : Nat) : Int))) := by
            ac_rfl
      _ = (if (mulDec a' b').neg then (-1 : Int) else 1) *
          (((a'.coeff : Int) * (b'.coeff : Int)) *
            (((10 ^ numPow (mulDec a' b') : Nat) : Int) *
              ((10 ^ denPow (mulDec a b) : Nat) : Int))) := by
            rw [hInt]
      _ = ((if (mulDec a' b').neg then (-1 : Int) else 1) *
            ((a'.coeff : Int) * (b'.coeff : Int)) *
            ((10 ^ numPow (mulDec a' b') : Nat) : Int)) *
          ((10 ^ denPow (mulDec a b) : Nat) : Int) := by
            ac_rfl

theorem mulDec_one_right (a : Dec) : mulDec a ⟨false, 1, 0⟩ = a := by
  cases a with
  | mk neg coeff exp =>
    cases neg <;> simp [mulDec]

theorem mulDec_comm (a b : Dec) : mulDec a b = mulDec b a := by
  cases a with
  | mk aneg ac ae =>
    cases b with
    | mk bneg bc be =>
      cases aneg <;> cases bneg <;>
        simp [mulDec, Nat.mul_comm, Int.add_comm]

theorem mulDec_assoc (a b c : Dec) :
    mulDec (mulDec a b) c = mulDec a (mulDec b c) := by
  cases a with
  | mk aneg ac ae =>
    cases b with
    | mk bneg bc be =>
      cases c with
      | mk cneg cc ce =>
        cases aneg <;> cases bneg <;> cases cneg <;>
          simp [mulDec, Nat.mul_assoc, Int.add_assoc]

theorem valEq_mulDec_zero_right (a : Dec) :
    valEq (mulDec a ⟨false, 0, 0⟩) ⟨false, 0, 0⟩ :=
  (valEq_zero_iff_coeff_zero).mpr (by simp [mulDec])

theorem mulDec_one_left (a : Dec) : mulDec ⟨false, 1, 0⟩ a = a := by
  rw [mulDec_comm]
  exact mulDec_one_right a

theorem valEq_mulDec_zero_left (a : Dec) :
    valEq (mulDec ⟨false, 0, 0⟩ a) ⟨false, 0, 0⟩ := by
  rw [mulDec_comm]
  exact valEq_mulDec_zero_right a

theorem normalized_unique {a b : Dec} (hab : valEq a b)
    (haN : normalizeDec a = a) (hbN : normalizeDec b = b) : a = b := by
  by_cases h0 : a.coeff = 0
  · have hb0 : b.coeff = 0 := zero_case_uniqueness hab haN h0
    rw [normalized_eq_zero_of_coeff_zero haN h0,
      normalized_eq_zero_of_coeff_zero hbN hb0]
  · have hb0 : b.coeff ≠ 0 := by
      intro hbz
      apply h0
      have hbb : b = ⟨false, 0, 0⟩ := normalized_eq_zero_of_coeff_zero hbN hbz
      rw [hbb] at hab
      exact coeff_zero_of_valEq_zero hab
    have hirr_a := isNormalized_coeff_irreducible haN
    have hirr_b := isNormalized_coeff_irreducible hbN
    have hna := valEq_nat_eq hab
    have hXY : numPow a + denPow b = numPow b + denPow a := by
      by_cases hne : numPow a + denPow b = numPow b + denPow a
      · exact hne
      · exfalso
        rcases (show numPow a + denPow b < numPow b + denPow a ∨
            numPow b + denPow a < numPow a + denPow b by omega) with hlt | hgt
        · obtain ⟨k, hk⟩ : ∃ k, numPow b + denPow a =
              (numPow a + denPow b) + (k + 1) :=
            ⟨numPow b + denPow a - (numPow a + denPow b) - 1, by omega⟩
          have hca : a.coeff = b.coeff * 10 ^ (k + 1) := by
            have key : a.coeff * 10 ^ (numPow a + denPow b) =
                (b.coeff * 10 ^ (k + 1)) * 10 ^ (numPow a + denPow b) := by
              calc a.coeff * 10 ^ (numPow a + denPow b) =
                    b.coeff * 10 ^ ((numPow a + denPow b) + (k + 1)) := by
                      rw [← hk]; exact hna
                _ = b.coeff * (10 ^ (numPow a + denPow b) * 10 ^ (k + 1)) := by
                      rw [Nat.pow_add]
                _ = (b.coeff * 10 ^ (k + 1)) * 10 ^ (numPow a + denPow b) := by
                      rw [Nat.mul_comm (10 ^ (numPow a + denPow b)) (10 ^ (k + 1)),
                        ← Nat.mul_assoc]
            exact Nat.mul_right_cancel
              (Nat.pow_pos (show (0 : Nat) < 10 by omega)) key
          rcases hirr_a with hza | hia
          · exact h0 hza
          · exact hia ⟨b.coeff * 10 ^ k, by
              calc a.coeff = b.coeff * 10 ^ (k + 1) := hca
                _ = b.coeff * (10 ^ k * 10) := by rw [Nat.pow_succ]
                _ = (b.coeff * 10 ^ k) * 10 := (Nat.mul_assoc _ _ _).symm
                _ = 10 * (b.coeff * 10 ^ k) := Nat.mul_comm _ _⟩
        · obtain ⟨k, hk⟩ : ∃ k, numPow a + denPow b =
              (numPow b + denPow a) + (k + 1) :=
            ⟨numPow a + denPow b - (numPow b + denPow a) - 1, by omega⟩
          have hcb : b.coeff = a.coeff * 10 ^ (k + 1) := by
            have key : b.coeff * 10 ^ (numPow b + denPow a) =
                (a.coeff * 10 ^ (k + 1)) * 10 ^ (numPow b + denPow a) := by
              calc b.coeff * 10 ^ (numPow b + denPow a) =
                    a.coeff * 10 ^ ((numPow b + denPow a) + (k + 1)) := by
                      rw [← hk]; exact hna.symm
                _ = a.coeff * (10 ^ (numPow b + denPow a) * 10 ^ (k + 1)) := by
                      rw [Nat.pow_add]
                _ = (a.coeff * 10 ^ (k + 1)) * 10 ^ (numPow b + denPow a) := by
                      rw [Nat.mul_comm (10 ^ (numPow b + denPow a)) (10 ^ (k + 1)),
                        ← Nat.mul_assoc]
            exact Nat.mul_right_cancel
              (Nat.pow_pos (show (0 : Nat) < 10 by omega)) key
          rcases hirr_b with hzb | hib
          · exact hb0 hzb
          · exact hib ⟨a.coeff * 10 ^ k, by
              calc b.coeff = a.coeff * 10 ^ (k + 1) := hcb
                _ = a.coeff * (10 ^ k * 10) := by rw [Nat.pow_succ]
                _ = (a.coeff * 10 ^ k) * 10 := (Nat.mul_assoc _ _ _).symm
                _ = 10 * (a.coeff * 10 ^ k) := Nat.mul_comm _ _⟩
    have hcoeff : a.coeff = b.coeff := by
      rw [hXY] at hna
      exact Nat.mul_right_cancel (Nat.pow_pos (show (0 : Nat) < 10 by omega)) hna
    have hneg : a.neg = b.neg := neg_eq_of_valEq_of_coeff_ne_zero hab h0 hb0
    have hexp : a.exp = b.exp := exp_eq_of_numDen_eq hXY
    cases a with
    | mk aneg ac ae =>
      cases b with
      | mk bneg bc be =>
        simp only [] at hneg hcoeff hexp
        subst hneg
        subst hcoeff
        subst hexp
        rfl

theorem normalizeDec_unique {a b : Dec} (hab : valEq a b) :
    normalizeDec a = normalizeDec b :=
  normalized_unique
    (valEq_trans (decimal_normalize_preserves_valEq a)
      (valEq_trans hab (valEq_symm (decimal_normalize_preserves_valEq b))))
    (decimal_normalize_idempotent a) (decimal_normalize_idempotent b)

theorem normalizeDec_eq_iff_valEq {a b : Dec} :
    normalizeDec a = normalizeDec b ↔ valEq a b := by
  constructor
  · intro h
    exact valEq_trans (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_trans (by rw [h]; exact valEq_refl _)
        (decimal_normalize_preserves_valEq b))
  · intro hab
    exact normalizeDec_unique hab

theorem valEq_normalizeDec_mulDec (a b : Dec) :
    valEq (normalizeDec (mulDec a b))
      (mulDec (normalizeDec a) (normalizeDec b)) :=
  valEq_trans (decimal_normalize_preserves_valEq (mulDec a b))
    (valEq_mulDec_congr (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_symm (decimal_normalize_preserves_valEq b)))

theorem normalizeDec_mulDec_normalized (a b : Dec) :
    normalizeDec (mulDec a b) =
      normalizeDec (mulDec (normalizeDec a) (normalizeDec b)) :=
  normalizeDec_unique
    (valEq_mulDec_congr (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_symm (decimal_normalize_preserves_valEq b)))

def gateOk (decidable executed semantic : Nat) (baseline : Bool) : Bool :=
  decide (0 < decidable) && decide (0 < executed) && decide (0 < semantic) && baseline

theorem gateOk_implies_coverage {decidable executed semantic : Nat} {baseline : Bool}
    (h : gateOk decidable executed semantic baseline = true) :
    0 < decidable ∧ 0 < executed ∧ 0 < semantic ∧ baseline = true := by
  simp [gateOk] at h
  exact ⟨h.1.1.1, h.1.1.2, h.1.2, h.2⟩

theorem not_gateOk_of_zero_semantic {decidable executed : Nat} {baseline : Bool} :
    gateOk decidable executed 0 baseline = false := by
  unfold gateOk
  cases hd : decide (0 < decidable) <;> cases he : decide (0 < executed) <;> cases baseline <;> rfl

/- Order on decimal values by cross-multiplication (denominators are
positive powers of ten). Draft model only. -/
def decLe (a b : Dec) : Prop :=
  (scaledPair a).1 * ((scaledPair b).2 : Int) ≤
    (scaledPair b).1 * ((scaledPair a).2 : Int)

theorem scaledPair_den_pos (d : Dec) : (0 : Int) < ((scaledPair d).2 : Int) := by
  cases d with
  | mk neg coeff exp =>
    cases exp with
    | ofNat n => simp [scaledPair]
    | negSucc n =>
      simp only [scaledPair]
      exact Int.ofNat_pos.mpr (Nat.pow_pos (by omega))

theorem decLe_refl (a : Dec) : decLe a a := by
  unfold decLe
  omega

theorem decLe_antisymm_valEq {a b : Dec} (h1 : decLe a b) (h2 : decLe b a) :
    valEq a b :=
  Int.le_antisymm h1 h2

theorem valEq_decLe {a b : Dec} (h : valEq a b) : decLe a b ∧ decLe b a := by
  unfold decLe valEq at *
  omega

theorem decLe_total (a b : Dec) : decLe a b ∨ decLe b a :=
  Int.le_total _ _

theorem decLe_trans {a b c : Dec} (h1 : decLe a b) (h2 : decLe b c) :
    decLe a c := by
  have hda := scaledPair_den_pos a
  have hdb := scaledPair_den_pos b
  have hdc := scaledPair_den_pos c
  have step1 : ((scaledPair a).1 * ((scaledPair b).2 : Int)) *
        ((scaledPair c).2 : Int) ≤
      ((scaledPair b).1 * ((scaledPair a).2 : Int)) *
        ((scaledPair c).2 : Int) :=
    Int.mul_le_mul_of_nonneg_right h1 (by omega)
  have step2 : ((scaledPair b).1 * ((scaledPair c).2 : Int)) *
        ((scaledPair a).2 : Int) ≤
      ((scaledPair c).1 * ((scaledPair b).2 : Int)) *
        ((scaledPair a).2 : Int) :=
    Int.mul_le_mul_of_nonneg_right h2 (by omega)
  have e1 : ((scaledPair a).1 * ((scaledPair b).2 : Int)) *
        ((scaledPair c).2 : Int) =
      ((scaledPair a).1 * ((scaledPair c).2 : Int)) *
        ((scaledPair b).2 : Int) :=
    Int.mul_right_comm _ _ _
  have e2 : ((scaledPair b).1 * ((scaledPair c).2 : Int)) *
        ((scaledPair a).2 : Int) =
      ((scaledPair b).1 * ((scaledPair a).2 : Int)) *
        ((scaledPair c).2 : Int) :=
    Int.mul_right_comm _ _ _
  have e3 : ((scaledPair c).1 * ((scaledPair b).2 : Int)) *
        ((scaledPair a).2 : Int) =
      ((scaledPair c).1 * ((scaledPair a).2 : Int)) *
        ((scaledPair b).2 : Int) :=
    Int.mul_right_comm _ _ _
  have hchain : ((scaledPair a).1 * ((scaledPair c).2 : Int)) *
        ((scaledPair b).2 : Int) ≤
      ((scaledPair c).1 * ((scaledPair a).2 : Int)) *
        ((scaledPair b).2 : Int) := by
    omega
  exact Int.le_of_mul_le_mul_right hchain hdb

theorem decLe_normalizeDec_iff {a b : Dec} :
    decLe (normalizeDec a) (normalizeDec b) ↔ decLe a b := by
  constructor
  · intro h
    exact decLe_trans (valEq_decLe (decimal_normalize_preserves_valEq a)).2
      (decLe_trans h (valEq_decLe (decimal_normalize_preserves_valEq b)).1)
  · intro h
    exact decLe_trans (valEq_decLe (decimal_normalize_preserves_valEq a)).1
      (decLe_trans h (valEq_decLe (decimal_normalize_preserves_valEq b)).2)

/-- Strict decimal order: `a` is value-less than `b`. -/
def decLt (a b : Dec) : Prop :=
  decLe a b ∧ ¬ valEq a b

theorem decLt_irrefl (a : Dec) : ¬ decLt a a :=
  fun h => h.2 (valEq_refl a)

theorem trichotomy_dec (a b : Dec) :
    decLt a b ∨ valEq a b ∨ decLt b a := by
  rcases decLe_total a b with h | h
  · by_cases heq : valEq a b
    · exact Or.inr (Or.inl heq)
    · exact Or.inl ⟨h, heq⟩
  · by_cases heq : valEq a b
    · exact Or.inr (Or.inl heq)
    · exact Or.inr (Or.inr ⟨h, fun hb => heq hb.symm⟩)

theorem decLt_trans {a b c : Dec} (h1 : decLt a b) (h2 : decLt b c) :
    decLt a c := by
  refine ⟨decLe_trans h1.1 h2.1, fun hac => ?_⟩
  have hba : valEq b a :=
    decLe_antisymm_valEq
      (decLe_trans h2.1 (valEq_decLe hac.symm).1) h1.1
  exact h1.2 hba.symm

theorem decLt_normalizeDec_iff {a b : Dec} :
    decLt (normalizeDec a) (normalizeDec b) ↔ decLt a b := by
  have hval : valEq (normalizeDec a) (normalizeDec b) → valEq a b :=
    fun h => valEq_trans (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_trans h (decimal_normalize_preserves_valEq b))
  have hval' : valEq a b → valEq (normalizeDec a) (normalizeDec b) :=
    fun h => valEq_trans (decimal_normalize_preserves_valEq a)
      (valEq_trans h (valEq_symm (decimal_normalize_preserves_valEq b)))
  constructor
  · intro h
    exact ⟨decLe_normalizeDec_iff.mp h.1, fun hv => h.2 (hval' hv)⟩
  · intro h
    exact ⟨decLe_normalizeDec_iff.mpr h.1, fun hv => h.2 (hval hv)⟩

/-- Sign flip of a decimal value. -/
def negDec (d : Dec) : Dec :=
  ⟨!d.neg, d.coeff, d.exp⟩

theorem negDec_negDec (a : Dec) : negDec (negDec a) = a := by
  cases a with
  | mk neg coeff exp =>
    cases neg <;> rfl

theorem scaledPair_negDec (d : Dec) :
    (scaledPair (negDec d)).1 = -(scaledPair d).1 ∧
      (scaledPair (negDec d)).2 = (scaledPair d).2 := by
  cases d with
  | mk neg coeff exp =>
    cases neg <;> cases exp <;> simp [scaledPair, negDec, Int.neg_mul]

theorem valEq_negDec_iff {a b : Dec} :
    valEq (negDec a) (negDec b) ↔ valEq a b := by
  unfold valEq
  rw [(scaledPair_negDec a).1, (scaledPair_negDec b).1,
    (scaledPair_negDec a).2, (scaledPair_negDec b).2,
    Int.neg_mul, Int.neg_mul]
  constructor <;> intro h <;> omega

theorem decLe_negDec_iff {a b : Dec} :
    decLe (negDec a) (negDec b) ↔ decLe b a := by
  unfold decLe
  rw [(scaledPair_negDec a).1, (scaledPair_negDec b).1,
    (scaledPair_negDec a).2, (scaledPair_negDec b).2,
    Int.neg_mul, Int.neg_mul]
  constructor <;> intro h <;> omega

theorem decLt_negDec_iff {a b : Dec} :
    decLt (negDec a) (negDec b) ↔ decLt b a := by
  constructor
  · intro h
    refine ⟨decLe_negDec_iff.mp h.1, fun hv => h.2 ?_⟩
    exact valEq_negDec_iff.mpr hv.symm
  · intro h
    refine ⟨decLe_negDec_iff.mpr h.1, fun hv => h.2 ?_⟩
    exact (valEq_negDec_iff.mp hv).symm

theorem normalizeFuel_negDec (fuel : Nat) (d : Dec) (h0 : d.coeff ≠ 0) :
    normalizeFuel fuel (negDec d) = negDec (normalizeFuel fuel d) := by
  induction fuel generalizing d with
  | zero => rfl
  | succ fuel ih =>
    by_cases h10 : d.coeff % 10 = 0
    · have h1 : normalizeFuel (fuel + 1) (negDec d) =
          normalizeFuel fuel ⟨!(d.neg), d.coeff / 10, d.exp + 1⟩ := by
        simp [normalizeFuel, negDec, h0, h10]
      have h2 : normalizeFuel (fuel + 1) d =
          normalizeFuel fuel ⟨d.neg, d.coeff / 10, d.exp + 1⟩ := by
        simp [normalizeFuel, h0, h10]
      rw [h1, h2]
      have h0' : d.coeff / 10 ≠ 0 := by
        intro hz
        apply h0
        omega
      exact ih ⟨d.neg, d.coeff / 10, d.exp + 1⟩ h0'
    · have h1 : normalizeFuel (fuel + 1) (negDec d) = negDec d := by
        simp [normalizeFuel, negDec, h0, h10]
      have h2 : normalizeFuel (fuel + 1) d = d := by
        simp [normalizeFuel, h0, h10]
      rw [h1, h2]

theorem normalizeDec_negDec_of_coeff_ne_zero {a : Dec} (h0 : a.coeff ≠ 0) :
    normalizeDec (negDec a) = negDec (normalizeDec a) := by
  have h1 : normalizeDec (negDec a) = normalizeFuel a.coeff (negDec a) := by
    simp [normalizeDec, negDec, h0]
  have h2 : normalizeDec a = normalizeFuel a.coeff a := by
    simp [normalizeDec, h0]
  rw [h1, h2]
  exact normalizeFuel_negDec a.coeff a h0

/- Addition model: align both operands to the smaller exponent,
add the signed coefficients, and keep that exponent. Rescaling an
operand to a smaller exponent multiplies its coefficient by a power
of ten and preserves its value, which makes the zero and negation
laws below direct (up to value equality). Draft model only. -/
def signedCoeff (d : Dec) : Int :=
  (if d.neg then -1 else 1) * (d.coeff : Int)

def alignCoeff (d : Dec) (e : Int) : Int :=
  signedCoeff d * (((10 ^ (d.exp - e).toNat) : Nat) : Int)

def addSum (a b : Dec) : Int :=
  alignCoeff a (min a.exp b.exp) + alignCoeff b (min a.exp b.exp)

def addDec (a b : Dec) : Dec :=
  ⟨decide (addSum a b < 0), (addSum a b).natAbs, min a.exp b.exp⟩

theorem signedCoeff_addDec (a b : Dec) :
    signedCoeff (addDec a b) = addSum a b := by
  unfold signedCoeff addDec
  by_cases h : addSum a b < 0
  · simp only [h, decide_true]
    have habs : (((addSum a b).natAbs : Nat) : Int) = -(addSum a b) := by
      omega
    rw [habs]
    simp
  · simp only [h, decide_false]
    have habs : (((addSum a b).natAbs : Nat) : Int) = addSum a b :=
      Int.natAbs_of_nonneg (by omega)
    rw [habs]
    simp

theorem valEq_rescale (d : Dec) (k : Nat) :
    valEq ⟨d.neg, d.coeff * 10 ^ k, d.exp - (k : Int)⟩ d := by
  induction k with
  | zero =>
    cases d with
    | mk neg coeff exp => simp [valEq_refl]
  | succ k ih =>
    have hmod : (d.coeff * 10 ^ (k + 1)) % 10 = 0 := by
      have h10 : d.coeff * 10 ^ (k + 1) = (d.coeff * 10 ^ k) * 10 := by
        rw [Nat.pow_succ, Nat.mul_assoc]
      rw [h10]
      omega
    have hhalf : (d.coeff * 10 ^ (k + 1)) / 10 = d.coeff * 10 ^ k := by
      have h10 : d.coeff * 10 ^ (k + 1) = (d.coeff * 10 ^ k) * 10 := by
        rw [Nat.pow_succ, Nat.mul_assoc]
      rw [h10, Nat.mul_div_cancel _ (by omega : 0 < 10)]
    have hexp : d.exp - ((k + 1 : Nat) : Int) + 1 = d.exp - (k : Int) := by
      push_cast
      omega
    have hstep := decimal_value_step d.neg (d.coeff * 10 ^ (k + 1)) hmod
      (d.exp - ((k + 1 : Nat) : Int))
    rw [hhalf, hexp] at hstep
    have hcast : ((k + 1 : Nat) : Int) = (k : Int) + 1 := by omega
    exact valEq_trans (valEq_symm hstep) ih

theorem signedCoeff_negDec (d : Dec) :
    signedCoeff (negDec d) = -signedCoeff d := by
  cases d with
  | mk neg coeff exp => cases neg <;> simp [negDec, signedCoeff]

theorem addDec_comm (a b : Dec) : addDec a b = addDec b a := by
  have hmin : min a.exp b.exp = min b.exp a.exp := by omega
  unfold addDec addSum
  rw [hmin, Int.add_comm (alignCoeff a _) (alignCoeff b _)]

theorem valEq_addDec_zero_right (a : Dec) :
    valEq (addDec a ⟨false, 0, 0⟩) a := by
  by_cases h0 : a.coeff = 0
  · have h1 : (addDec a ⟨false, 0, 0⟩).coeff = 0 := by
      simp [addDec, addSum, alignCoeff, signedCoeff, h0]
    have h2 : valEq (addDec a ⟨false, 0, 0⟩) ⟨false, 0, 0⟩ :=
      valEq_zero_iff_coeff_zero.mpr h1
    have h3 : valEq a ⟨false, 0, 0⟩ := valEq_zero_iff_coeff_zero.mpr h0
    exact valEq_trans h2 (valEq_symm h3)
  · generalize he : min a.exp 0 = e
    have hsum : addSum a ⟨false, 0, 0⟩ = alignCoeff a e := by
      simp [addSum, alignCoeff, signedCoeff, he]
    have hpos : (0 : Int) < (a.coeff : Int) *
        (((10 ^ (a.exp - e).toNat) : Nat) : Int) :=
      Int.mul_pos (Int.ofNat_pos.mpr (Nat.pos_of_ne_zero h0))
        (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
    have hdec : addDec a ⟨false, 0, 0⟩ =
        ⟨a.neg, a.coeff * 10 ^ (a.exp - e).toNat, e⟩ := by
      cases ha : a.neg
      · have hs : alignCoeff a e =
            (a.coeff : Int) * (((10 ^ (a.exp - e).toNat) : Nat) : Int) := by
          simp [alignCoeff, signedCoeff, ha]
        have hnot : ¬ alignCoeff a e < 0 := by rw [hs]; omega
        simp [addDec, hsum, hs, hnot, ha, he, Int.natAbs_mul]
        omega
      · have hs : alignCoeff a e =
            -((a.coeff : Int) * (((10 ^ (a.exp - e).toNat) : Nat) : Int)) := by
          simp [alignCoeff, signedCoeff, ha, Int.neg_mul]
        have hlt : alignCoeff a e < 0 := by rw [hs]; omega
        simp [addDec, hsum, hs, hlt, ha, he, Int.natAbs_mul]
        omega
    have hexp : e = a.exp - (((a.exp - e).toNat : Nat) : Int) := by
      have hle : e ≤ a.exp := by
        rw [← he]; omega
      have hnn := Int.toNat_of_nonneg (show (0 : Int) ≤ a.exp - e by omega)
      omega
    have hresc := valEq_rescale a (a.exp - e).toNat
    rw [← hexp] at hresc
    rw [hdec]
    exact hresc

theorem valEq_addDec_zero_left (a : Dec) :
    valEq (addDec ⟨false, 0, 0⟩ a) a := by
  rw [addDec_comm]
  exact valEq_addDec_zero_right a

theorem valEq_addDec_neg_self (a : Dec) :
    valEq (addDec a (negDec a)) ⟨false, 0, 0⟩ := by
  apply valEq_zero_iff_coeff_zero.mpr
  have hsum : addSum a (negDec a) = 0 := by
    unfold addSum
    have hmin : min a.exp (negDec a).exp = a.exp := by simp [negDec]
    rw [hmin]
    unfold alignCoeff
    rw [signedCoeff_negDec]
    simp [negDec]
    omega
  simp [addDec, hsum]

theorem add_exp_identity {x y : Int} :
    (x - min x y).toNat + (min x y).toNat +
      ((-x).toNat + (-y).toNat) =
    x.toNat + (-y).toNat + (-(min x y)).toNat := by omega

theorem scaledPair_fst_addDec (a b : Dec) :
    (scaledPair (addDec a b)).1 =
      addSum a b * (((10 ^ numPow (addDec a b)) : Nat) : Int) := by
  simp only [scaledPair_num_den]
  rw [← signedCoeff_addDec]
  rfl

theorem addDec_master (a b : Dec) :
    (scaledPair (addDec a b)).1 *
        (((10 ^ (denPow a + denPow b)) : Nat) : Int) =
      ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) +
        (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
        (((10 ^ denPow (addDec a b)) : Nat) : Int) := by
  have term : ∀ d o : Dec,
      min a.exp b.exp = min d.exp o.exp →
      ((-a.exp).toNat + (-b.exp).toNat =
        (-d.exp).toNat + (-o.exp).toNat) →
      alignCoeff d (min a.exp b.exp) *
          (((10 ^ numPow (addDec a b)) : Nat) : Int) *
          (((10 ^ (denPow a + denPow b)) : Nat) : Int) =
        signedCoeff d * (((10 ^ numPow d) : Nat) : Int) *
          (((10 ^ denPow o) : Nat) : Int) *
          (((10 ^ denPow (addDec a b)) : Nat) : Int) := by
    intro d o hdmin hden
    have h1 : numPow (addDec a b) = (min a.exp b.exp).toNat :=
      numPow_eq_toNat _
    have h2 : denPow (addDec a b) = (-(min a.exp b.exp)).toNat :=
      denPow_eq_toNat_neg _
    have hexp : (d.exp - min a.exp b.exp).toNat + numPow (addDec a b) +
        (denPow a + denPow b) =
        numPow d + denPow o + denPow (addDec a b) := by
      rw [h1, h2, hdmin, numPow_eq_toNat d,
        denPow_eq_toNat_neg o, denPow_eq_toNat_neg a, denPow_eq_toNat_neg b,
        hden]
      exact add_exp_identity
    unfold alignCoeff
    simp only [Int.mul_assoc, ← Nat.pow_add, ← Int.ofNat_mul]
    congr 1
    congr 1
    congr 1
    all_goals omega
  have hA := term a b rfl rfl
  have hminba : min a.exp b.exp = min b.exp a.exp := by omega
  have hB := term b a hminba (Nat.add_comm _ _)
  rw [scaledPair_fst_addDec]
  simp only [scaledPair_num_den]
  unfold signedCoeff at hA hB
  rw [show addSum a b * (((10 ^ numPow (addDec a b)) : Nat) : Int) *
        (((10 ^ (denPow a + denPow b)) : Nat) : Int) =
      alignCoeff a (min a.exp b.exp) *
          (((10 ^ numPow (addDec a b)) : Nat) : Int) *
          (((10 ^ (denPow a + denPow b)) : Nat) : Int) +
        alignCoeff b (min a.exp b.exp) *
          (((10 ^ numPow (addDec a b)) : Nat) : Int) *
          (((10 ^ (denPow a + denPow b)) : Nat) : Int) from by
        unfold addSum
        rw [Int.add_mul, Int.add_mul]]
  rw [hA, hB, Int.add_mul]

theorem valEq_addDec_congr {a a' b b' : Dec} (ha : valEq a a')
    (hb : valEq b b') : valEq (addDec a b) (addDec a' b') := by
  have ha2 : (scaledPair a).1 * (((10 ^ denPow a') : Nat) : Int) =
      (scaledPair a').1 * (((10 ^ denPow a) : Nat) : Int) := by
    unfold valEq at ha
    simpa only [scaledPair_num_den] using ha
  have hb2 : (scaledPair b).1 * (((10 ^ denPow b') : Nat) : Int) =
      (scaledPair b').1 * (((10 ^ denPow b) : Nat) : Int) := by
    unfold valEq at hb
    simpa only [scaledPair_num_den] using hb
  have hpow : ∀ x y : Nat, (((10 ^ (x + y)) : Nat) : Int) =
      (((10 ^ x) : Nat) : Int) * (((10 ^ y) : Nat) : Int) := by
    intro x y
    rw [Nat.pow_add]
    exact Int.ofNat_mul _ _
  have hP : (((10 ^ (denPow a + denPow b)) : Nat) : Int) =
      (((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) :=
    hpow _ _
  have hP' : (((10 ^ (denPow a' + denPow b')) : Nat) : Int) =
      (((10 ^ denPow a') : Nat) : Int) * (((10 ^ denPow b') : Nat) : Int) :=
    hpow _ _
  have ht1 : (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
        (((10 ^ (denPow a' + denPow b')) : Nat) : Int) =
      (scaledPair a').1 * (((10 ^ denPow b') : Nat) : Int) *
        (((10 ^ (denPow a + denPow b)) : Nat) : Int) := by
    rw [hP, hP']
    calc (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
            ((((10 ^ denPow a') : Nat) : Int) * (((10 ^ denPow b') : Nat) : Int))
        = ((scaledPair a).1 * (((10 ^ denPow a') : Nat) : Int)) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow b') : Nat) : Int)) := by
          ac_rfl
      _ = ((scaledPair a').1 * (((10 ^ denPow a) : Nat) : Int)) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow b') : Nat) : Int)) := by
          rw [ha2]
      _ = (scaledPair a').1 * (((10 ^ denPow b') : Nat) : Int) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int)) := by
          ac_rfl
  have ht2 : (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ (denPow a' + denPow b')) : Nat) : Int) =
      (scaledPair b').1 * (((10 ^ denPow a') : Nat) : Int) *
        (((10 ^ (denPow a + denPow b)) : Nat) : Int) := by
    rw [hP, hP']
    calc (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
            ((((10 ^ denPow a') : Nat) : Int) * (((10 ^ denPow b') : Nat) : Int))
        = (((scaledPair b).1 * (((10 ^ denPow b') : Nat) : Int))) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow a') : Nat) : Int)) := by
          ac_rfl
      _ = (((scaledPair b').1 * (((10 ^ denPow b) : Nat) : Int))) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow a') : Nat) : Int)) := by
          rw [hb2]
      _ = (scaledPair b').1 * (((10 ^ denPow a') : Nat) : Int) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int)) := by
          ac_rfl
  have key : (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) +
        (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
        (((10 ^ (denPow a' + denPow b')) : Nat) : Int)) =
      (((scaledPair a').1 * (((10 ^ denPow b') : Nat) : Int) +
        (scaledPair b').1 * (((10 ^ denPow a') : Nat) : Int)) *
        (((10 ^ (denPow a + denPow b)) : Nat) : Int)) := by
    rw [Int.add_mul, Int.add_mul, ht1, ht2]
  have hpos : (0 : Int) < (((10 ^ (denPow a + denPow b)) : Nat) : Int) *
      (((10 ^ (denPow a' + denPow b')) : Nat) : Int) :=
    Int.mul_pos (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
      (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
  have hne : (((10 ^ (denPow a + denPow b)) : Nat) : Int) *
      (((10 ^ (denPow a' + denPow b')) : Nat) : Int) ≠ 0 := by omega
  unfold valEq
  apply Int.eq_of_mul_eq_mul_right hne
  calc (scaledPair (addDec a b)).1 *
          (((scaledPair (addDec a' b')).2 : Nat) : Int) *
          ((((10 ^ (denPow a + denPow b)) : Nat) : Int) *
            (((10 ^ (denPow a' + denPow b')) : Nat) : Int))
      = ((scaledPair (addDec a b)).1 *
            (((10 ^ (denPow a + denPow b)) : Nat) : Int)) *
          ((((scaledPair (addDec a' b')).2 : Nat) : Int) *
            (((10 ^ (denPow a' + denPow b')) : Nat) : Int)) := by ac_rfl
    _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) +
          (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow (addDec a b)) : Nat) : Int)) *
          ((((scaledPair (addDec a' b')).2 : Nat) : Int) *
            (((10 ^ (denPow a' + denPow b')) : Nat) : Int)) := by
        rw [addDec_master]
    _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) +
          (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ (denPow a' + denPow b')) : Nat) : Int)) *
          ((((scaledPair (addDec a b)).2 : Nat) : Int) *
            (((scaledPair (addDec a' b')).2 : Nat) : Int)) := by
        have hds : ∀ d : Dec, ((scaledPair d).2 : Int) =
            (((10 ^ denPow d) : Nat) : Int) := by
          intro d
          simp only [scaledPair_num_den]
        rw [hds (addDec a b), hds (addDec a' b')]
        ac_rfl
    _ = (((scaledPair a').1 * (((10 ^ denPow b') : Nat) : Int) +
          (scaledPair b').1 * (((10 ^ denPow a') : Nat) : Int)) *
          (((10 ^ (denPow a + denPow b)) : Nat) : Int)) *
          ((((scaledPair (addDec a b)).2 : Nat) : Int) *
            (((scaledPair (addDec a' b')).2 : Nat) : Int)) := by
        rw [key]
    _ = (((scaledPair a').1 * (((10 ^ denPow b') : Nat) : Int) +
          (scaledPair b').1 * (((10 ^ denPow a') : Nat) : Int)) *
          (((10 ^ denPow (addDec a' b')) : Nat) : Int)) *
          ((((scaledPair (addDec a b)).2 : Nat) : Int) *
            (((10 ^ (denPow a + denPow b)) : Nat) : Int)) := by
        have hds : ∀ d : Dec, ((scaledPair d).2 : Int) =
            (((10 ^ denPow d) : Nat) : Int) := by
          intro d
          simp only [scaledPair_num_den]
        rw [hds (addDec a b), hds (addDec a' b')]
        ac_rfl
    _ = ((scaledPair (addDec a' b')).1 *
          (((10 ^ (denPow a' + denPow b')) : Nat) : Int)) *
          ((((scaledPair (addDec a b)).2 : Nat) : Int) *
            (((10 ^ (denPow a + denPow b)) : Nat) : Int)) := by
        rw [← addDec_master]
    _ = (scaledPair (addDec a' b')).1 *
          (((scaledPair (addDec a b)).2 : Nat) : Int) *
          ((((10 ^ (denPow a + denPow b)) : Nat) : Int) *
            (((10 ^ (denPow a' + denPow b')) : Nat) : Int)) := by
        ac_rfl

theorem valEq_normalizeDec_addDec (a b : Dec) :
    valEq (normalizeDec (addDec a b))
      (addDec (normalizeDec a) (normalizeDec b)) :=
  valEq_trans (decimal_normalize_preserves_valEq (addDec a b))
    (valEq_addDec_congr (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_symm (decimal_normalize_preserves_valEq b)))

theorem normalizeDec_addDec_normalized (a b : Dec) :
    normalizeDec (addDec a b) =
      normalizeDec (addDec (normalizeDec a) (normalizeDec b)) :=
  normalizeDec_unique
    (valEq_addDec_congr (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_symm (decimal_normalize_preserves_valEq b)))

theorem signedCoeff_mulDec (a c : Dec) :
    signedCoeff (mulDec a c) = signedCoeff a * signedCoeff c := by
  cases a with
  | mk an ac ae =>
    cases c with
    | mk cn cc ce =>
      cases an <;> cases cn <;>
        simp [signedCoeff, mulDec, Int.mul_assoc, Int.mul_comm, Int.neg_mul, Int.mul_neg, Int.neg_neg]

theorem scaledPair_fst_eq (d : Dec) :
    (scaledPair d).1 = signedCoeff d * (((10 ^ numPow d) : Nat) : Int) := by
  simp only [scaledPair_num_den]
  rfl

theorem mulDec_master (a c : Dec) :
    (scaledPair (mulDec a c)).1 *
        ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) =
      ((scaledPair a).1 * (scaledPair c).1) *
        (((10 ^ denPow (mulDec a c)) : Nat) : Int) := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hexp : numPow (mulDec a c) + denPow a + denPow c =
      numPow a + numPow c + denPow (mulDec a c) := by
    rw [numPow_eq_toNat (mulDec a c), denPow_eq_toNat_neg a,
      denPow_eq_toNat_neg c, numPow_eq_toNat a, numPow_eq_toNat c,
      denPow_eq_toNat_neg (mulDec a c)]
    simp only [mulDec]
    omega
  have hexp' : numPow (mulDec a c) + (denPow a + denPow c) =
      numPow a + (numPow c + denPow (mulDec a c)) := by omega
  calc (scaledPair (mulDec a c)).1 *
          ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))
      = (signedCoeff a * signedCoeff c) *
          ((((10 ^ numPow (mulDec a c)) : Nat) : Int) *
            ((((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int))) := by
        rw [scaledPair_fst_eq, signedCoeff_mulDec, hds a, hds c]
        ac_rfl
    _ = (signedCoeff a * signedCoeff c) *
          (((10 ^ (numPow (mulDec a c) + (denPow a + denPow c))) : Nat) : Int) := by
        simp only [← Int.ofNat_mul, ← Nat.pow_add]
    _ = (signedCoeff a * signedCoeff c) *
          (((10 ^ (numPow a + (numPow c + denPow (mulDec a c)))) : Nat) : Int) := by
        rw [hexp']
    _ = ((signedCoeff a * (((10 ^ numPow a) : Nat) : Int)) *
          (signedCoeff c * (((10 ^ numPow c) : Nat) : Int))) *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int) := by
        rw [Nat.pow_add, Nat.pow_add]
        simp only [Int.ofNat_mul]
        ac_rfl
    _ = ((scaledPair a).1 * (scaledPair c).1) *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int) := by
        rw [scaledPair_fst_eq a, scaledPair_fst_eq c]

theorem decLe_mulDec_mono {a b c : Dec} (hc : decLe ⟨false, 0, 0⟩ c)
    (h : decLe a b) : decLe (mulDec a c) (mulDec b c) := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hVc : (0 : Int) ≤ (scaledPair c).1 := by
    unfold decLe at hc
    simpa [scaledPair] using hc
  have hF2 : (0 : Int) ≤ (scaledPair c).1 *
      (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
      (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
      (((scaledPair c).2 : Nat) : Int) := by
    have hdc := scaledPair_den_pos c
    refine Int.mul_nonneg ?_ (by omega)
    refine Int.mul_nonneg ?_ (Int.ofNat_nonneg _)
    exact Int.mul_nonneg hVc (Int.ofNat_nonneg _)
  have hpos : (0 : Int) < ((((scaledPair a).2 : Nat) : Int) *
        (((scaledPair c).2 : Nat) : Int)) *
      ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) :=
    Int.mul_pos (Int.mul_pos (scaledPair_den_pos a) (scaledPair_den_pos c))
      (Int.mul_pos (scaledPair_den_pos b) (scaledPair_den_pos c))
  unfold decLe at h ⊢
  apply Int.le_of_mul_le_mul_right _ hpos
  calc (scaledPair (mulDec a c)).1 *
          (((scaledPair (mulDec b c)).2 : Nat) : Int) *
          (((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)))
      = ((scaledPair (mulDec a c)).1 *
            ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) *
          ((((scaledPair (mulDec b c)).2 : Nat) : Int) *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
        ac_rfl
    _ = (((scaledPair a).1 * (scaledPair c).1) *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int)) *
          ((((scaledPair (mulDec b c)).2 : Nat) : Int) *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
        rw [mulDec_master]
    _ = ((scaledPair c).1 *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
            (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
            (((scaledPair c).2 : Nat) : Int)) *
          ((scaledPair a).1 * (((scaledPair b).2 : Nat) : Int)) := by
        rw [hds (mulDec b c)]
        ac_rfl
    _ ≤ ((scaledPair c).1 *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
            (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
            (((scaledPair c).2 : Nat) : Int)) *
          ((scaledPair b).1 * (((scaledPair a).2 : Nat) : Int)) :=
        Int.mul_le_mul_of_nonneg_left h hF2
    _ = ((scaledPair (mulDec b c)).1 *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) *
          ((((scaledPair (mulDec a c)).2 : Nat) : Int) *
            ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
        rw [mulDec_master, hds (mulDec a c)]
        ac_rfl
    _ = (scaledPair (mulDec b c)).1 *
          (((scaledPair (mulDec a c)).2 : Nat) : Int) *
          (((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
        ac_rfl

theorem decLe_addDec_mono_right {a b c : Dec} (h : decLe a b) :
    decLe (addDec a c) (addDec b c) := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hpow : ∀ x y : Nat, (((10 ^ (x + y)) : Nat) : Int) =
      (((10 ^ x) : Nat) : Int) * (((10 ^ y) : Nat) : Int) := by
    intro x y
    rw [Nat.pow_add]
    exact Int.ofNat_mul _ _
  have hF2 : (0 : Int) ≤ (((10 ^ denPow (addDec a c)) : Nat) : Int) *
      (((10 ^ denPow (addDec b c)) : Nat) : Int) *
      (((10 ^ denPow c) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int) := by
    refine Int.mul_nonneg ?_ (Int.ofNat_nonneg _)
    refine Int.mul_nonneg ?_ (Int.ofNat_nonneg _)
    exact Int.mul_nonneg (Int.ofNat_nonneg _) (Int.ofNat_nonneg _)
  have hpos : (0 : Int) < (((10 ^ (denPow a + denPow c)) : Nat) : Int) *
      (((10 ^ (denPow b + denPow c)) : Nat) : Int) :=
    Int.mul_pos (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
      (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
  unfold decLe at h ⊢
  apply Int.le_of_mul_le_mul_right _ hpos
  calc (scaledPair (addDec a c)).1 *
          (((scaledPair (addDec b c)).2 : Nat) : Int) *
          ((((10 ^ (denPow a + denPow c)) : Nat) : Int) *
            (((10 ^ (denPow b + denPow c)) : Nat) : Int))
      = ((scaledPair (addDec a c)).1 *
            (((10 ^ (denPow a + denPow c)) : Nat) : Int)) *
          ((((10 ^ denPow (addDec b c)) : Nat) : Int) *
            (((10 ^ (denPow b + denPow c)) : Nat) : Int)) := by
        rw [hds (addDec b c)]
        ac_rfl
    _ = (((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow (addDec a c)) : Nat) : Int)) *
          ((((10 ^ denPow (addDec b c)) : Nat) : Int) *
            (((10 ^ (denPow b + denPow c)) : Nat) : Int)) := by
        rw [addDec_master]
    _ = ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) *
          ((scaledPair a).1 * (((scaledPair b).2 : Nat) : Int)) +
        ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)) *
          ((scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
            (((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
        rw [hpow (denPow b) (denPow c), hds b, Int.add_mul, Int.add_mul]
        ac_rfl
    _ ≤ ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) *
          ((scaledPair b).1 * (((scaledPair a).2 : Nat) : Int)) +
        ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)) *
          ((scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
            (((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
        have hh := Int.mul_le_mul_of_nonneg_left h hF2
        omega
    _ = ((((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
          (((10 ^ denPow (addDec b c)) : Nat) : Int)) *
          ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ (denPow a + denPow c)) : Nat) : Int))) := by
        rw [hpow (denPow a) (denPow c), hds a, Int.add_mul, Int.add_mul]
        ac_rfl
    _ = ((scaledPair (addDec b c)).1 *
            (((10 ^ (denPow b + denPow c)) : Nat) : Int)) *
          ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ (denPow a + denPow c)) : Nat) : Int)) := by
        rw [← addDec_master]
    _ = (scaledPair (addDec b c)).1 *
          (((scaledPair (addDec a c)).2 : Nat) : Int) *
          ((((10 ^ (denPow a + denPow c)) : Nat) : Int) *
            (((10 ^ (denPow b + denPow c)) : Nat) : Int)) := by
        rw [hds (addDec a c)]
        ac_rfl

theorem decLe_addDec_mono_left {a b c : Dec} (h : decLe a b) :
    decLe (addDec c a) (addDec c b) := by
  rw [addDec_comm c a, addDec_comm c b]
  exact decLe_addDec_mono_right h

theorem valEq_addDec_assoc {a b c : Dec} :
    valEq (addDec (addDec a b) c) (addDec a (addDec b c)) := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hpow : ∀ x y : Nat, (((10 ^ (x + y)) : Nat) : Int) =
      (((10 ^ x) : Nat) : Int) * (((10 ^ y) : Nat) : Int) := by
    intro x y
    rw [Nat.pow_add]
    exact Int.ofNat_mul _ _
  have hL : (scaledPair (addDec (addDec a b) c)).1 *
        ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int)) =
      ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
          (((10 ^ denPow b) : Nat) : Int)) *
        (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int) := by
    have hne : (((10 ^ denPow (addDec a b)) : Nat) : Int) ≠ 0 := by
      have hpos : (0 : Int) < (((10 ^ denPow (addDec a b)) : Nat) : Int) :=
        Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))
      omega
    apply Int.eq_of_mul_eq_mul_right hne
    calc (scaledPair (addDec (addDec a b) c)).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) *
            (((10 ^ denPow (addDec a b)) : Nat) : Int)
        = ((scaledPair (addDec (addDec a b) c)).1 *
              (((10 ^ (denPow (addDec a b) + denPow c)) : Nat) : Int)) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int)) := by
          rw [hpow (denPow (addDec a b)) (denPow c)]
          ac_rfl
      _ = (((scaledPair (addDec a b)).1 * (((10 ^ denPow c) : Nat) : Int) +
              (scaledPair c).1 * (((10 ^ denPow (addDec a b)) : Nat) : Int)) *
            (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int)) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int)) := by
          rw [addDec_master]
      _ = (((scaledPair (addDec a b)).1 *
              ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int))) *
            (((10 ^ denPow c) : Nat) : Int) +
          (scaledPair c).1 * (((10 ^ denPow (addDec a b)) : Nat) : Int) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int))) *
            (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int) := by
          simp only [Int.add_mul]
          ac_rfl
      _ = ((((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) +
              (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow (addDec a b)) : Nat) : Int)) *
            (((10 ^ denPow c) : Nat) : Int) +
          (scaledPair c).1 * (((10 ^ denPow (addDec a b)) : Nat) : Int) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int))) *
            (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int) := by
          rw [← hpow (denPow a) (denPow b), addDec_master]
      _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec a b)) : Nat) : Int)) *
            (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int) := by
          simp only [Int.add_mul]
          ac_rfl
      _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int)) *
            (((10 ^ denPow (addDec a b)) : Nat) : Int) := by
          ac_rfl
  have hR : (scaledPair (addDec a (addDec b c))).1 *
        ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int)) =
      ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
          (((10 ^ denPow b) : Nat) : Int)) *
        (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int) := by
    have hne : (((10 ^ denPow (addDec b c)) : Nat) : Int) ≠ 0 := by
      have hpos : (0 : Int) < (((10 ^ denPow (addDec b c)) : Nat) : Int) :=
        Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))
      omega
    apply Int.eq_of_mul_eq_mul_right hne
    calc (scaledPair (addDec a (addDec b c))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)
        = ((scaledPair (addDec a (addDec b c))).1 *
              (((10 ^ (denPow a + denPow (addDec b c))) : Nat) : Int)) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          rw [hpow (denPow a) (denPow (addDec b c))]
          ac_rfl
      _ = (((scaledPair a).1 * (((10 ^ denPow (addDec b c)) : Nat) : Int) +
              (scaledPair (addDec b c)).1 * (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int)) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          rw [addDec_master]
      _ = (((scaledPair a).1 * (((10 ^ denPow (addDec b c)) : Nat) : Int) *
              ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) +
            (scaledPair (addDec b c)).1 *
              ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) *
              (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int)) := by
          simp only [Int.add_mul]
          ac_rfl
      _ = (((scaledPair a).1 * (((10 ^ denPow (addDec b c)) : Nat) : Int) *
              ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) +
            ((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
              (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
              (((10 ^ denPow (addDec b c)) : Nat) : Int) *
              (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int)) := by
          rw [← hpow (denPow b) (denPow c), addDec_master]
      _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int) := by
          simp only [Int.add_mul]
          ac_rfl
      _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int)) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int) := by
          ac_rfl
  have hne3 : ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
      (((10 ^ denPow c) : Nat) : Int)) ≠ 0 := by
    have hpos : (0 : Int) < ((((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) :=
      Int.mul_pos (Int.mul_pos
      (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
      (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))))
      (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
    omega
  unfold valEq
  apply Int.eq_of_mul_eq_mul_right hne3
  calc (scaledPair (addDec (addDec a b) c)).1 *
          (((scaledPair (addDec a (addDec b c))).2 : Nat) : Int) *
          ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int))
      = ((scaledPair (addDec (addDec a b) c)).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int))) *
          (((scaledPair (addDec a (addDec b c))).2 : Nat) : Int) := by ac_rfl
    _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec (addDec a b) c)) : Nat) : Int)) *
          (((scaledPair (addDec a (addDec b c))).2 : Nat) : Int) := by
        rw [hL]
    _ = (((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (addDec b c))) : Nat) : Int)) *
          (((scaledPair (addDec (addDec a b) c)).2 : Nat) : Int) := by
        rw [hds (addDec (addDec a b) c), hds (addDec a (addDec b c))]
        ac_rfl
    _ = ((scaledPair (addDec a (addDec b c))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int))) *
          (((scaledPair (addDec (addDec a b) c)).2 : Nat) : Int) := by
        rw [← hR]
    _ = (scaledPair (addDec a (addDec b c))).1 *
          (((scaledPair (addDec (addDec a b) c)).2 : Nat) : Int) *
          ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int)) := by ac_rfl

theorem valEq_mulDec_addDec_distrib {a b c : Dec} :
    valEq (mulDec a (addDec b c)) (addDec (mulDec a b) (mulDec a c)) := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hpow : ∀ x y : Nat, (((10 ^ (x + y)) : Nat) : Int) =
      (((10 ^ x) : Nat) : Int) * (((10 ^ y) : Nat) : Int) := by
    intro x y
    rw [Nat.pow_add]
    exact Int.ofNat_mul _ _
  have hX : (scaledPair (mulDec a (addDec b c))).1 *
        ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int)) =
      ((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
        (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int) := by
    have hne : (((10 ^ denPow (addDec b c)) : Nat) : Int) ≠ 0 := by
      have hpos : (0 : Int) < (((10 ^ denPow (addDec b c)) : Nat) : Int) :=
        Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))
      omega
    apply Int.eq_of_mul_eq_mul_right hne
    calc (scaledPair (mulDec a (addDec b c))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)
        = ((scaledPair (mulDec a (addDec b c))).1 *
              ((((scaledPair a).2 : Nat) : Int) *
                (((scaledPair (addDec b c)).2 : Nat) : Int))) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          rw [hds (addDec b c), hds a]
          ac_rfl
      _ = (((scaledPair a).1 * (scaledPair (addDec b c)).1) *
            (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int)) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          rw [mulDec_master]
      _ = ((scaledPair a).1 *
            ((scaledPair (addDec b c)).1 *
              (((10 ^ (denPow b + denPow c)) : Nat) : Int))) *
            (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int) := by
          rw [hpow (denPow b) (denPow c)]
          ac_rfl
      _ = ((scaledPair a).1 *
            (((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
              (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
              (((10 ^ denPow (addDec b c)) : Nat) : Int))) *
            (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int) := by
          rw [addDec_master]
      _ = (((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)) *
            (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int) := by
          simp only [Int.add_mul, Int.mul_add]
          ac_rfl
      _ = (((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int)) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int) := by ac_rfl
  have hY : (scaledPair (addDec (mulDec a b) (mulDec a c))).1 *
        ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int)) =
      ((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
        (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int) := by
    have hne : ((((10 ^ denPow (mulDec a b)) : Nat) : Int) *
        (((10 ^ denPow (mulDec a c)) : Nat) : Int)) ≠ 0 := by
      have hpos : (0 : Int) < ((((10 ^ denPow (mulDec a b)) : Nat) : Int) *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int)) :=
        Int.mul_pos (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
          (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
      omega
    apply Int.eq_of_mul_eq_mul_right hne
    calc (scaledPair (addDec (mulDec a b) (mulDec a c))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) *
            ((((10 ^ denPow (mulDec a b)) : Nat) : Int) *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int))
        = ((scaledPair (addDec (mulDec a b) (mulDec a c))).1 *
              (((10 ^ (denPow (mulDec a b) + denPow (mulDec a c))) : Nat) : Int)) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) := by
          rw [hpow (denPow (mulDec a b)) (denPow (mulDec a c))]
          ac_rfl
      _ = (((scaledPair (mulDec a b)).1 *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int) +
            (scaledPair (mulDec a c)).1 *
              (((10 ^ denPow (mulDec a b)) : Nat) : Int)) *
            (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int)) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) := by
          rw [addDec_master]
      _ = (((scaledPair (mulDec a b)).1 *
              ((((scaledPair a).2 : Nat) : Int) * (((scaledPair b).2 : Nat) : Int)) *
              ((((10 ^ denPow (mulDec a c)) : Nat) : Int) *
                (((scaledPair c).2 : Nat) : Int)) +
            (scaledPair (mulDec a c)).1 *
              ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
              ((((10 ^ denPow (mulDec a b)) : Nat) : Int) *
                (((scaledPair b).2 : Nat) : Int))) *
            (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int)) := by
          rw [hds a, hds b, hds c]
          simp only [Int.add_mul]
          ac_rfl
      _ = (((scaledPair a).1 * (scaledPair b).1 *
              (((10 ^ denPow (mulDec a b)) : Nat) : Int) *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
              (((10 ^ denPow (mulDec a b)) : Nat) : Int) *
              (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int)) := by
          rw [mulDec_master a b, mulDec_master a c, hds b, hds c]
          ac_rfl
      _ = (((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            ((((10 ^ denPow (mulDec a b)) : Nat) : Int) *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int))) *
            (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int) := by
          simp only [Int.add_mul]
          ac_rfl
      _ = (((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int)) *
            ((((10 ^ denPow (mulDec a b)) : Nat) : Int) *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int)) := by ac_rfl
  have hne3 : ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
      (((10 ^ denPow c) : Nat) : Int)) ≠ 0 := by
    have hpos : (0 : Int) < ((((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) :=
      Int.mul_pos (Int.mul_pos
        (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
        (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega))))
        (Int.ofNat_pos.mpr (Nat.pow_pos (show (0 : Nat) < 10 by omega)))
    omega
  unfold valEq
  apply Int.eq_of_mul_eq_mul_right hne3
  calc (scaledPair (mulDec a (addDec b c))).1 *
          (((scaledPair (addDec (mulDec a b) (mulDec a c))).2 : Nat) : Int) *
          ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int))
      = ((scaledPair (mulDec a (addDec b c))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int))) *
          (((scaledPair (addDec (mulDec a b) (mulDec a c))).2 : Nat) : Int) := by
        ac_rfl
    _ = (((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (mulDec a (addDec b c))) : Nat) : Int)) *
          (((scaledPair (addDec (mulDec a b) (mulDec a c))).2 : Nat) : Int) := by
        rw [hX]
    _ = (((scaledPair a).1 * (scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair a).1 * (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow (addDec (mulDec a b) (mulDec a c))) : Nat) : Int)) *
          (((scaledPair (mulDec a (addDec b c))).2 : Nat) : Int) := by
        rw [hds (mulDec a (addDec b c)), hds (addDec (mulDec a b) (mulDec a c))]
        ac_rfl
    _ = ((scaledPair (addDec (mulDec a b) (mulDec a c))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int))) *
          (((scaledPair (mulDec a (addDec b c))).2 : Nat) : Int) := by
        rw [← hY]
    _ = (scaledPair (addDec (mulDec a b) (mulDec a c))).1 *
          (((scaledPair (mulDec a (addDec b c))).2 : Nat) : Int) *
          ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int)) := by ac_rfl

theorem addSum_negDec (a b : Dec) :
    addSum (negDec a) (negDec b) = -addSum a b := by
  have ea : (negDec a).exp = a.exp := rfl
  have eb : (negDec b).exp = b.exp := rfl
  simp only [addSum, alignCoeff, signedCoeff_negDec, ea, eb, Int.neg_mul]
  omega

theorem negDec_mulDec (a b : Dec) :
    negDec (mulDec a b) = mulDec (negDec a) b := by
  cases a with
  | mk an ac ae =>
    cases b with
    | mk bn bc be =>
      cases an <;> cases bn <;> simp [negDec, mulDec]

theorem valEq_negDec_addDec {a b : Dec} :
    valEq (addDec (negDec a) (negDec b)) (negDec (addDec a b)) := by
  have hexp : (addDec (negDec a) (negDec b)).exp = (addDec a b).exp := rfl
  have hnum : numPow (addDec (negDec a) (negDec b)) = numPow (addDec a b) := by
    rw [numPow_eq_toNat, numPow_eq_toNat, hexp]
  have hden : denPow (addDec (negDec a) (negDec b)) = denPow (addDec a b) := by
    rw [denPow_eq_toNat_neg, denPow_eq_toNat_neg, hexp]
  have hV : (scaledPair (addDec (negDec a) (negDec b))).1 =
      -(scaledPair (addDec a b)).1 := by
    rw [scaledPair_fst_addDec, scaledPair_fst_addDec, addSum_negDec, hnum]
    simp [Int.neg_mul]
  have hD : (scaledPair (addDec (negDec a) (negDec b))).2 =
      (scaledPair (addDec a b)).2 := by
    simp only [scaledPair_num_den]
    rw [hden]
  unfold valEq
  rw [hV, (scaledPair_negDec (addDec a b)).1, hD, (scaledPair_negDec (addDec a b)).2]

theorem valEq_addDec_negDec_left {a b : Dec} :
    valEq (addDec (negDec a) b) (negDec (addDec a (negDec b))) := by
  have h := valEq_negDec_addDec (a := a) (b := negDec b)
  rwa [negDec_negDec] at h

theorem decLe_mulDec_mono_left {a b c : Dec} (hc : decLe ⟨false, 0, 0⟩ c)
    (h : decLe a b) : decLe (mulDec c a) (mulDec c b) := by
  rw [mulDec_comm c a, mulDec_comm c b]
  exact decLe_mulDec_mono hc h

theorem valEq_mulDec_addDec_distrib_left {a b c : Dec} :
    valEq (mulDec (addDec a b) c) (addDec (mulDec a c) (mulDec b c)) := by
  have h := valEq_mulDec_addDec_distrib (a := c) (b := a) (c := b)
  rw [mulDec_comm c a, mulDec_comm c b] at h
  rw [mulDec_comm (addDec a b) c]
  exact h

/-- Subtraction as addition of the negation. Draft model only. -/
def subDec (a b : Dec) : Dec :=
  addDec a (negDec b)

theorem valEq_subDec_self (a : Dec) :
    valEq (subDec a a) ⟨false, 0, 0⟩ :=
  valEq_addDec_neg_self a

theorem decLe_subDec_zero_iff {a b : Dec} :
    decLe (subDec a b) ⟨false, 0, 0⟩ ↔ decLe a b := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hpow : ∀ x y : Nat, (((10 ^ (x + y)) : Nat) : Int) =
      (((10 ^ x) : Nat) : Int) * (((10 ^ y) : Nat) : Int) := by
    intro x y
    rw [Nat.pow_add]
    exact Int.ofNat_mul _ _
  have hden_n : denPow (negDec b) = denPow b := by
    cases b with
    | mk bn bc be => cases be <;> rfl
  have hkey : (scaledPair (subDec a b)).1 *
        ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int)) =
      ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) -
        (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
        (((10 ^ denPow (subDec a b)) : Nat) : Int) := by
    unfold subDec
    calc (scaledPair (addDec a (negDec b))).1 *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int))
        = (scaledPair (addDec a (negDec b))).1 *
            (((10 ^ (denPow a + denPow (negDec b))) : Nat) : Int) := by
          rw [hpow (denPow a) (denPow (negDec b)), hden_n]
      _ = ((scaledPair a).1 * (((10 ^ denPow (negDec b)) : Nat) : Int) +
            (scaledPair (negDec b)).1 * (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (negDec b))) : Nat) : Int) :=
          addDec_master a (negDec b)
      _ = ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) -
            (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow (addDec a (negDec b))) : Nat) : Int) := by
          rw [hden_n, (scaledPair_negDec b).1, Int.neg_mul, Int.sub_eq_add_neg]
  have hpos1 : (0 : Int) < ((((10 ^ denPow a) : Nat) : Int) *
      (((10 ^ denPow b) : Nat) : Int)) :=
    Int.mul_pos (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
      (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
  have hpos2 : (0 : Int) < (((10 ^ denPow (subDec a b)) : Nat) : Int) :=
    Int.ofNat_pos.mpr (Nat.pow_pos (by omega))
  constructor
  · intro h
    have h1 : (scaledPair (subDec a b)).1 ≤ 0 := by
      unfold decLe at h
      simpa [scaledPair] using h
    have hP : (0 : Int) ≤ ((((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow b) : Nat) : Int)) := by omega
    have h2 : ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) -
          (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow (subDec a b)) : Nat) : Int) ≤ 0 := by
      rw [← hkey]
      have hh := Int.mul_le_mul_of_nonneg_right h1 hP
      simpa using hh
    have h3 : (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) -
          (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) ≤ 0 := by
      apply Int.le_of_mul_le_mul_right _ hpos2
      simpa using h2
    unfold decLe
    rw [hds a, hds b]
    omega
  · intro h
    have h3 : (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) -
          (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) ≤ 0 := by
      unfold decLe at h
      rw [hds a, hds b] at h
      omega
    have hP2 : (0 : Int) ≤ (((10 ^ denPow (subDec a b)) : Nat) : Int) := by omega
    have h2 : ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) -
          (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow (subDec a b)) : Nat) : Int) ≤ 0 := by
      have hh := Int.mul_le_mul_of_nonneg_right h3 hP2
      simpa using hh
    have h1 : (scaledPair (subDec a b)).1 ≤ 0 := by
      apply Int.le_of_mul_le_mul_right _ hpos1
      rw [hkey]
      simpa using h2
    unfold decLe
    simpa [scaledPair] using h1

theorem decLe_subDec_mono_right {a b c : Dec} (h : decLe a b) :
    decLe (subDec a c) (subDec b c) :=
  decLe_addDec_mono_right h

theorem decLe_subDec_mono_left_rev {a b c : Dec} (h : decLe a b) :
    decLe (subDec c b) (subDec c a) :=
  decLe_addDec_mono_left (decLe_negDec_iff.mpr h)

theorem valEq_subDec_subDec {a b c : Dec} :
    valEq (subDec (subDec a b) c) (subDec a (addDec b c)) :=
  valEq_trans valEq_addDec_assoc
    (valEq_addDec_congr (valEq_refl a) valEq_negDec_addDec)

theorem valEq_addDec_subDec {a b c : Dec} :
    valEq (addDec (subDec a b) c) (subDec (addDec a c) b) := by
  have h1 : valEq (addDec (subDec a b) c) (addDec a (addDec (negDec b) c)) :=
    valEq_addDec_assoc
  have h2 : valEq (addDec a (addDec (negDec b) c)) (addDec a (addDec c (negDec b))) :=
    valEq_addDec_congr (valEq_refl a) (by
      rw [addDec_comm (negDec b) c]
      exact valEq_refl _)
  have h3 : valEq (addDec a (addDec c (negDec b))) (subDec (addDec a c) b) :=
    valEq_symm valEq_addDec_assoc
  exact valEq_trans h1 (valEq_trans h2 h3)

theorem valEq_addDec_cancel_right {a b c : Dec}
    (h : valEq (addDec a c) (addDec b c)) : valEq a b := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hpow : ∀ x y : Nat, (((10 ^ (x + y)) : Nat) : Int) =
      (((10 ^ x) : Nat) : Int) * (((10 ^ y) : Nat) : Int) := by
    intro x y
    rw [Nat.pow_add]
    exact Int.ofNat_mul _ _
  have hne1 : ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
      (((10 ^ denPow (addDec b c)) : Nat) : Int)) ≠ 0 := by
    have hpos : (0 : Int) < ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
        (((10 ^ denPow (addDec b c)) : Nat) : Int)) :=
      Int.mul_pos (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
        (Int.ofNat_pos.mpr (Nat.pow_pos (by omega)))
    omega
  have hneC : (((10 ^ denPow c) : Nat) : Int) ≠ 0 := by
    have hpos : (0 : Int) < (((10 ^ denPow c) : Nat) : Int) :=
      Int.ofNat_pos.mpr (Nat.pow_pos (by omega))
    omega
  have hstep1 : ((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
        (((10 ^ (denPow b + denPow c)) : Nat) : Int) =
      ((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
        (((10 ^ (denPow a + denPow c)) : Nat) : Int) := by
    apply Int.eq_of_mul_eq_mul_right hne1
    calc (((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ (denPow b + denPow c)) : Nat) : Int)) *
          ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int))
        = (((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow (addDec a c)) : Nat) : Int)) *
          ((((10 ^ (denPow b + denPow c)) : Nat) : Int) *
            (((10 ^ denPow (addDec b c)) : Nat) : Int)) := by ac_rfl
      _ = ((scaledPair (addDec a c)).1 *
            (((10 ^ (denPow a + denPow c)) : Nat) : Int)) *
            ((((10 ^ (denPow b + denPow c)) : Nat) : Int) *
              (((10 ^ denPow (addDec b c)) : Nat) : Int)) := by
          rw [← addDec_master a c]
      _ = ((scaledPair (addDec a c)).1 *
            (((scaledPair (addDec b c)).2 : Nat) : Int)) *
            ((((10 ^ (denPow a + denPow c)) : Nat) : Int) *
              (((10 ^ (denPow b + denPow c)) : Nat) : Int)) := by
          rw [← hds (addDec b c)]
          ac_rfl
      _ = ((scaledPair (addDec b c)).1 *
            (((scaledPair (addDec a c)).2 : Nat) : Int)) *
            ((((10 ^ (denPow a + denPow c)) : Nat) : Int) *
              (((10 ^ (denPow b + denPow c)) : Nat) : Int)) := by
          unfold valEq at h
          rw [h]
      _ = ((scaledPair (addDec b c)).1 *
            (((10 ^ (denPow b + denPow c)) : Nat) : Int)) *
            ((((scaledPair (addDec a c)).2 : Nat) : Int) *
              (((10 ^ (denPow a + denPow c)) : Nat) : Int)) := by ac_rfl
      _ = (((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
          (((10 ^ denPow (addDec b c)) : Nat) : Int)) *
            ((((scaledPair (addDec a c)).2 : Nat) : Int) *
              (((10 ^ (denPow a + denPow c)) : Nat) : Int)) := by
          rw [addDec_master b c]
      _ = (((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
          (((10 ^ (denPow a + denPow c)) : Nat) : Int)) *
            ((((10 ^ denPow (addDec a c)) : Nat) : Int) *
              (((10 ^ denPow (addDec b c)) : Nat) : Int)) := by
          rw [hds (addDec a c)]
          ac_rfl
  have hstep2 : ((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
        (((10 ^ denPow b) : Nat) : Int) =
      ((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
        (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
        (((10 ^ denPow a) : Nat) : Int) := by
    apply Int.eq_of_mul_eq_mul_right hneC
    calc (((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow b) : Nat) : Int)) *
          (((10 ^ denPow c) : Nat) : Int)
        = ((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ (denPow b + denPow c)) : Nat) : Int) := by
          rw [hpow (denPow b) (denPow c)]
          ac_rfl
      _ = ((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
          (((10 ^ (denPow a + denPow c)) : Nat) : Int) := hstep1
      _ = (((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
          (((10 ^ denPow a) : Nat) : Int)) *
          (((10 ^ denPow c) : Nat) : Int) := by
          rw [hpow (denPow a) (denPow c)]
          ac_rfl
  have heq : (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
        (((10 ^ denPow c) : Nat) : Int) +
      (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow b) : Nat) : Int) =
    (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow c) : Nat) : Int) +
      (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow b) : Nat) : Int) := by
    calc (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int) +
          (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
            (((10 ^ denPow b) : Nat) : Int)
        = ((scaledPair a).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int)) *
            (((10 ^ denPow b) : Nat) : Int) := by
          rw [Int.add_mul]
          ac_rfl
      _ = ((scaledPair b).1 * (((10 ^ denPow c) : Nat) : Int) +
            (scaledPair c).1 * (((10 ^ denPow b) : Nat) : Int)) *
            (((10 ^ denPow a) : Nat) : Int) := hstep2
      _ = (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int) +
          (scaledPair c).1 * (((10 ^ denPow a) : Nat) : Int) *
            (((10 ^ denPow b) : Nat) : Int) := by
          rw [Int.add_mul]
          ac_rfl
  have hfin : (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) *
        (((10 ^ denPow c) : Nat) : Int) =
      (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) *
        (((10 ^ denPow c) : Nat) : Int) := by omega
  unfold valEq
  rw [hds a, hds b]
  apply Int.eq_of_mul_eq_mul_right hneC
  exact hfin

theorem decLt_addDec_mono_right {a b c : Dec} (h : decLt a b) :
    decLt (addDec a c) (addDec b c) :=
  ⟨decLe_addDec_mono_right h.1, fun hv => h.2 (valEq_addDec_cancel_right hv)⟩

theorem scaledPair_fst_ne_zero {c : Dec} (hc : c.coeff ≠ 0) :
    (scaledPair c).1 ≠ 0 := by
  rw [scaledPair_fst_eq]
  apply Int.mul_ne_zero
  · cases hcneg : c.neg <;> simp [signedCoeff, hcneg] <;> omega
  · have hpos : (0 : Int) < (((10 ^ numPow c) : Nat) : Int) :=
      Int.ofNat_pos.mpr (Nat.pow_pos (by omega))
    omega

theorem valEq_mulDec_cancel_right {a b c : Dec} (hc : c.coeff ≠ 0)
    (h : valEq (mulDec a c) (mulDec b c)) : valEq a b := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hVc := scaledPair_fst_ne_zero hc
  have hpow_ne : ∀ d : Dec, (((10 ^ denPow d) : Nat) : Int) ≠ 0 := by
    intro d
    have hpos : (0 : Int) < (((10 ^ denPow d) : Nat) : Int) :=
      Int.ofNat_pos.mpr (Nat.pow_pos (by omega))
    omega
  have hFne : (scaledPair c).1 *
      (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
      (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
      (((10 ^ denPow c) : Nat) : Int) ≠ 0 :=
    Int.mul_ne_zero (Int.mul_ne_zero (Int.mul_ne_zero hVc (hpow_ne _)) (hpow_ne _)) (hpow_ne _)
  have key : ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int)) *
        ((scaledPair c).1 *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
          (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int)) =
      ((scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
        ((scaledPair c).1 *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
          (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
          (((10 ^ denPow c) : Nat) : Int)) := by
    calc ((scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int)) *
          ((scaledPair c).1 *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
            (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
            (((10 ^ denPow c) : Nat) : Int))
        = (((scaledPair a).1 * (scaledPair c).1) *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int)) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int) *
              (((10 ^ denPow (mulDec b c)) : Nat) : Int)) := by ac_rfl
      _ = ((scaledPair (mulDec a c)).1 *
            ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) *
            ((((10 ^ denPow b) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int) *
              (((10 ^ denPow (mulDec b c)) : Nat) : Int)) := by
          rw [← mulDec_master a c]
      _ = ((scaledPair (mulDec a c)).1 *
            (((scaledPair (mulDec b c)).2 : Nat) : Int)) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          rw [hds a, hds c, ← hds (mulDec b c)]
          ac_rfl
      _ = ((scaledPair (mulDec b c)).1 *
            (((scaledPair (mulDec a c)).2 : Nat) : Int)) *
            ((((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow b) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          unfold valEq at h
          rw [h]
      _ = ((scaledPair (mulDec b c)).1 *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) *
            ((((scaledPair (mulDec a c)).2 : Nat) : Int) *
              (((10 ^ denPow a) : Nat) : Int) * (((10 ^ denPow c) : Nat) : Int)) := by
          rw [hds b, hds c]
          ac_rfl
      _ = ((scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int)) *
            ((scaledPair c).1 *
              (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
              (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
              (((10 ^ denPow c) : Nat) : Int)) := by
          rw [mulDec_master b c, hds (mulDec a c)]
          ac_rfl
  have hfin : (scaledPair a).1 * (((10 ^ denPow b) : Nat) : Int) =
      (scaledPair b).1 * (((10 ^ denPow a) : Nat) : Int) :=
    Int.eq_of_mul_eq_mul_right hFne key
  unfold valEq
  rwa [hds a, hds b]

theorem decLt_mulDec_mono_right {a b c : Dec} (hc : decLe ⟨false, 0, 0⟩ c)
    (hc0 : c.coeff ≠ 0) (h : decLt a b) :
    decLt (mulDec a c) (mulDec b c) :=
  ⟨decLe_mulDec_mono hc h.1,
    fun hv => h.2 (valEq_mulDec_cancel_right hc0 hv)⟩

theorem valEq_addDec_cancel_left {a b c : Dec}
    (h : valEq (addDec c a) (addDec c b)) : valEq a b := by
  rw [addDec_comm c a, addDec_comm c b] at h
  exact valEq_addDec_cancel_right h

theorem decLt_addDec_mono_left {a b c : Dec} (h : decLt a b) :
    decLt (addDec c a) (addDec c b) :=
  ⟨decLe_addDec_mono_left h.1,
    fun hv => h.2 (valEq_addDec_cancel_left hv)⟩

theorem valEq_mulDec_cancel_left {a b c : Dec} (hc : c.coeff ≠ 0)
    (h : valEq (mulDec c a) (mulDec c b)) : valEq a b := by
  rw [mulDec_comm c a, mulDec_comm c b] at h
  exact valEq_mulDec_cancel_right hc h

theorem decLt_mulDec_mono_left {a b c : Dec} (hc : decLe ⟨false, 0, 0⟩ c)
    (hc0 : c.coeff ≠ 0) (h : decLt a b) :
    decLt (mulDec c a) (mulDec c b) :=
  ⟨decLe_mulDec_mono_left hc h.1,
    fun hv => h.2 (valEq_mulDec_cancel_left hc0 hv)⟩

theorem mulDec_negDec_right (a c : Dec) :
    mulDec a (negDec c) = negDec (mulDec a c) := by
  rw [mulDec_comm a (negDec c), ← negDec_mulDec, mulDec_comm c a]

theorem decLe_mulDec_mono_neg_right {a b c : Dec} (hc : decLe c ⟨false, 0, 0⟩)
    (h : decLe a b) : decLe (mulDec b c) (mulDec a c) := by
  have h2 : decLe (negDec ⟨false, 0, 0⟩) (negDec c) :=
    decLe_negDec_iff.mpr hc
  have hz : valEq (⟨false, 0, 0⟩ : Dec) (negDec ⟨false, 0, 0⟩) := by
    show valEq ⟨false, 0, 0⟩ ⟨true, 0, 0⟩
    exact (decimal_zero_valEq true 0).symm
  have hneg : decLe ⟨false, 0, 0⟩ (negDec c) :=
    decLe_trans (valEq_decLe hz).1 h2
  have hmono := decLe_mulDec_mono hneg h
  rw [mulDec_negDec_right, mulDec_negDec_right] at hmono
  exact decLe_negDec_iff.mp hmono

theorem decLt_mulDec_mono_neg_right {a b c : Dec} (hc : decLe c ⟨false, 0, 0⟩)
    (hc0 : c.coeff ≠ 0) (h : decLt a b) :
    decLt (mulDec b c) (mulDec a c) :=
  ⟨decLe_mulDec_mono_neg_right hc h.1,
    fun hv => h.2 (valEq_mulDec_cancel_right hc0 hv).symm⟩

theorem decLt_subDec_mono_right {a b c : Dec} (h : decLt a b) :
    decLt (subDec a c) (subDec b c) :=
  ⟨decLe_subDec_mono_right h.1,
    fun hv => h.2 (valEq_addDec_cancel_right hv)⟩

theorem decLt_subDec_mono_left_rev {a b c : Dec} (h : decLt a b) :
    decLt (subDec c b) (subDec c a) :=
  ⟨decLe_subDec_mono_left_rev h.1,
    fun hv => h.2 ((valEq_negDec_iff.mp (valEq_addDec_cancel_left hv)).symm)⟩

theorem valEq_addDec_addDec_negDec_right (a c : Dec) :
    valEq (addDec (addDec a c) (negDec c)) a :=
  valEq_trans valEq_addDec_assoc
    (valEq_trans (valEq_addDec_congr (valEq_refl a) (valEq_addDec_neg_self c))
      (valEq_addDec_zero_right a))

theorem decLe_addDec_cancel_right_iff {a b c : Dec} :
    decLe (addDec a c) (addDec b c) ↔ decLe a b := by
  constructor
  · intro h
    have hmono := decLe_addDec_mono_right (c := negDec c) h
    have ha := valEq_addDec_addDec_negDec_right a c
    have hb := valEq_addDec_addDec_negDec_right b c
    exact decLe_trans (valEq_decLe ha).2 (decLe_trans hmono (valEq_decLe hb).1)
  · intro h
    exact decLe_addDec_mono_right h

theorem decLe_addDec_cancel_left_iff {a b c : Dec} :
    decLe (addDec c a) (addDec c b) ↔ decLe a b := by
  rw [addDec_comm c a, addDec_comm c b]
  exact decLe_addDec_cancel_right_iff (a := a) (b := b) (c := c)

theorem decLe_subDec_cancel_right_iff {a b c : Dec} :
    decLe (subDec a c) (subDec b c) ↔ decLe a b := by
  show decLe (addDec a (negDec c)) (addDec b (negDec c)) ↔ decLe a b
  exact decLe_addDec_cancel_right_iff

theorem decLt_addDec_cancel_right_iff {a b c : Dec} :
    decLt (addDec a c) (addDec b c) ↔ decLt a b := by
  constructor
  · intro h
    exact ⟨decLe_addDec_cancel_right_iff.mp h.1,
      fun hv => h.2 (valEq_addDec_congr hv (valEq_refl c))⟩
  · intro h
    exact ⟨decLe_addDec_mono_right h.1,
      fun hv => h.2 (valEq_addDec_cancel_right hv)⟩

theorem decLt_addDec_cancel_left_iff {a b c : Dec} :
    decLt (addDec c a) (addDec c b) ↔ decLt a b := by
  constructor
  · intro h
    exact ⟨decLe_addDec_cancel_left_iff.mp h.1,
      fun hv => h.2 (valEq_addDec_congr (valEq_refl c) hv)⟩
  · intro h
    exact ⟨decLe_addDec_mono_left h.1,
      fun hv => h.2 (valEq_addDec_cancel_left hv)⟩

theorem decLt_subDec_cancel_right_iff {a b c : Dec} :
    decLt (subDec a c) (subDec b c) ↔ decLt a b := by
  show decLt (addDec a (negDec c)) (addDec b (negDec c)) ↔ decLt a b
  exact decLt_addDec_cancel_right_iff

theorem decLe_subDec_cancel_left_iff {a b c : Dec} :
    decLe (subDec c a) (subDec c b) ↔ decLe b a := by
  show decLe (addDec c (negDec a)) (addDec c (negDec b)) ↔ decLe b a
  rw [decLe_addDec_cancel_left_iff]
  exact decLe_negDec_iff

theorem valEq_normalizeDec_subDec (a b : Dec) :
    valEq (normalizeDec (subDec a b))
      (subDec (normalizeDec a) (normalizeDec b)) :=
  valEq_trans (decimal_normalize_preserves_valEq (subDec a b))
    (valEq_addDec_congr (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_negDec_iff.mpr (valEq_symm (decimal_normalize_preserves_valEq b))))

theorem normalizeDec_subDec_normalized (a b : Dec) :
    normalizeDec (subDec a b) =
      normalizeDec (subDec (normalizeDec a) (normalizeDec b)) :=
  normalizeDec_unique
    (valEq_addDec_congr (valEq_symm (decimal_normalize_preserves_valEq a))
      (valEq_negDec_iff.mpr (valEq_symm (decimal_normalize_preserves_valEq b))))

theorem decLt_subDec_cancel_left_iff {a b c : Dec} :
    decLt (subDec c a) (subDec c b) ↔ decLt b a := by
  show decLt (addDec c (negDec a)) (addDec c (negDec b)) ↔ decLt b a
  rw [decLt_addDec_cancel_left_iff]
  exact decLt_negDec_iff

theorem decLe_mulDec_cancel_right_iff {a b c : Dec}
    (hc : decLe ⟨false, 0, 0⟩ c) (hc0 : c.coeff ≠ 0) :
    decLe (mulDec a c) (mulDec b c) ↔ decLe a b := by
  have hds : ∀ d : Dec, (((scaledPair d).2 : Nat) : Int) =
      (((10 ^ denPow d) : Nat) : Int) := by
    intro d
    simp only [scaledPair_num_den]
  have hVc : (0 : Int) ≤ (scaledPair c).1 := by
    unfold decLe at hc
    simpa [scaledPair] using hc
  have hVcne := scaledPair_fst_ne_zero hc0
  have hVcpos : (0 : Int) < (scaledPair c).1 := by omega
  have hF2pos : (0 : Int) < (scaledPair c).1 *
      (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
      (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
      (((scaledPair c).2 : Nat) : Int) :=
    Int.mul_pos (Int.mul_pos (Int.mul_pos hVcpos
      (Int.ofNat_pos.mpr (Nat.pow_pos (by omega))))
      (Int.ofNat_pos.mpr (Nat.pow_pos (by omega))))
      (scaledPair_den_pos c)
  have hFpos : (0 : Int) < ((((scaledPair a).2 : Nat) : Int) *
        (((scaledPair c).2 : Nat) : Int)) *
      ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) :=
    Int.mul_pos (Int.mul_pos (scaledPair_den_pos a) (scaledPair_den_pos c))
      (Int.mul_pos (scaledPair_den_pos b) (scaledPair_den_pos c))
  have keyA : (scaledPair (mulDec a c)).1 *
        (((scaledPair (mulDec b c)).2 : Nat) : Int) *
        (((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
          ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) =
      ((scaledPair c).1 *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
          (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
          (((scaledPair c).2 : Nat) : Int)) *
        ((scaledPair a).1 * (((scaledPair b).2 : Nat) : Int)) := by
    calc (scaledPair (mulDec a c)).1 *
          (((scaledPair (mulDec b c)).2 : Nat) : Int) *
          (((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)))
        = ((scaledPair (mulDec a c)).1 *
            ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) *
            ((((scaledPair (mulDec b c)).2 : Nat) : Int) *
              ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
          ac_rfl
      _ = (((scaledPair a).1 * (scaledPair c).1) *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int)) *
            ((((scaledPair (mulDec b c)).2 : Nat) : Int) *
              ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
          rw [mulDec_master]
      _ = ((scaledPair c).1 *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
            (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
            (((scaledPair c).2 : Nat) : Int)) *
            ((scaledPair a).1 * (((scaledPair b).2 : Nat) : Int)) := by
          rw [hds (mulDec b c)]
          ac_rfl
  have keyB : (scaledPair (mulDec b c)).1 *
        (((scaledPair (mulDec a c)).2 : Nat) : Int) *
        (((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
          ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) =
      ((scaledPair c).1 *
          (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
          (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
          (((scaledPair c).2 : Nat) : Int)) *
        ((scaledPair b).1 * (((scaledPair a).2 : Nat) : Int)) := by
    calc (scaledPair (mulDec b c)).1 *
          (((scaledPair (mulDec a c)).2 : Nat) : Int) *
          (((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)))
        = ((scaledPair (mulDec b c)).1 *
            ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) *
            ((((scaledPair (mulDec a c)).2 : Nat) : Int) *
              ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
          ac_rfl
      _ = (((scaledPair b).1 * (scaledPair c).1) *
            (((10 ^ denPow (mulDec b c)) : Nat) : Int)) *
            ((((scaledPair (mulDec a c)).2 : Nat) : Int) *
              ((((scaledPair a).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int))) := by
          rw [mulDec_master]
      _ = ((scaledPair c).1 *
            (((10 ^ denPow (mulDec a c)) : Nat) : Int) *
            (((10 ^ denPow (mulDec b c)) : Nat) : Int) *
            (((scaledPair c).2 : Nat) : Int)) *
            ((scaledPair b).1 * (((scaledPair a).2 : Nat) : Int)) := by
          rw [hds (mulDec a c)]
          ac_rfl
  constructor
  · intro h
    unfold decLe at h ⊢
    have hFnn : (0 : Int) ≤ ((((scaledPair a).2 : Nat) : Int) *
          (((scaledPair c).2 : Nat) : Int)) *
        ((((scaledPair b).2 : Nat) : Int) * (((scaledPair c).2 : Nat) : Int)) := by
      omega
    have hmul := Int.mul_le_mul_of_nonneg_right h hFnn
    rw [keyA, keyB] at hmul
    exact Int.le_of_mul_le_mul_left hmul hF2pos
  · intro h
    exact decLe_mulDec_mono hc h

theorem decLt_mulDec_cancel_right_iff {a b c : Dec}
    (hc : decLe ⟨false, 0, 0⟩ c) (hc0 : c.coeff ≠ 0) :
    decLt (mulDec a c) (mulDec b c) ↔ decLt a b := by
  constructor
  · intro h
    exact ⟨(decLe_mulDec_cancel_right_iff hc hc0).mp h.1,
      fun hv => h.2 (valEq_mulDec_congr hv (valEq_refl c))⟩
  · intro h
    exact ⟨decLe_mulDec_mono hc h.1,
      fun hv => h.2 (valEq_mulDec_cancel_right hc0 hv)⟩

theorem decLe_mulDec_cancel_left_iff {a b c : Dec}
    (hc : decLe ⟨false, 0, 0⟩ c) (hc0 : c.coeff ≠ 0) :
    decLe (mulDec c a) (mulDec c b) ↔ decLe a b := by
  rw [mulDec_comm c a, mulDec_comm c b]
  exact decLe_mulDec_cancel_right_iff hc hc0

theorem decLt_mulDec_cancel_left_iff {a b c : Dec}
    (hc : decLe ⟨false, 0, 0⟩ c) (hc0 : c.coeff ≠ 0) :
    decLt (mulDec c a) (mulDec c b) ↔ decLt a b := by
  constructor
  · intro h
    exact ⟨(decLe_mulDec_cancel_left_iff hc hc0).mp h.1,
      fun hv => h.2 (valEq_mulDec_congr (valEq_refl c) hv)⟩
  · intro h
    exact ⟨decLe_mulDec_mono_left hc h.1,
      fun hv => h.2 (valEq_mulDec_cancel_left hc0 hv)⟩

theorem decLe_mulDec_cancel_neg_right_iff {a b c : Dec}
    (hc : decLe c ⟨false, 0, 0⟩) (hc0 : c.coeff ≠ 0) :
    decLe (mulDec a c) (mulDec b c) ↔ decLe b a := by
  have h2 : decLe (negDec ⟨false, 0, 0⟩) (negDec c) :=
    decLe_negDec_iff.mpr hc
  have hz : valEq (⟨false, 0, 0⟩ : Dec) (negDec ⟨false, 0, 0⟩) := by
    show valEq ⟨false, 0, 0⟩ ⟨true, 0, 0⟩
    exact (decimal_zero_valEq true 0).symm
  have hneg : decLe ⟨false, 0, 0⟩ (negDec c) :=
    decLe_trans (valEq_decLe hz).1 h2
  have hc0' : (negDec c).coeff ≠ 0 := hc0
  have e1 : ∀ x : Dec, mulDec x c = negDec (mulDec x (negDec c)) := by
    intro x
    rw [mulDec_negDec_right, negDec_negDec]
  rw [e1, e1, decLe_negDec_iff]
  exact decLe_mulDec_cancel_right_iff hneg hc0'

theorem decLt_mulDec_cancel_neg_right_iff {a b c : Dec}
    (hc : decLe c ⟨false, 0, 0⟩) (hc0 : c.coeff ≠ 0) :
    decLt (mulDec a c) (mulDec b c) ↔ decLt b a := by
  constructor
  · intro h
    exact ⟨(decLe_mulDec_cancel_neg_right_iff hc hc0).mp h.1,
      fun hv => h.2 (valEq_mulDec_congr hv (valEq_refl c)).symm⟩
  · intro h
    exact ⟨decLe_mulDec_mono_neg_right hc h.1,
      fun hv => h.2 (valEq_mulDec_cancel_right hc0 hv).symm⟩

theorem decLe_mulDec_mono_neg_left {a b c : Dec} (hc : decLe c ⟨false, 0, 0⟩)
    (h : decLe a b) : decLe (mulDec c b) (mulDec c a) := by
  rw [mulDec_comm c b, mulDec_comm c a]
  exact decLe_mulDec_mono_neg_right hc h

theorem decLt_mulDec_mono_neg_left {a b c : Dec} (hc : decLe c ⟨false, 0, 0⟩)
    (hc0 : c.coeff ≠ 0) (h : decLt a b) :
    decLt (mulDec c b) (mulDec c a) :=
  ⟨decLe_mulDec_mono_neg_left hc h.1,
    fun hv => h.2 (valEq_mulDec_cancel_left hc0 hv).symm⟩

theorem decLe_mulDec_cancel_neg_left_iff {a b c : Dec}
    (hc : decLe c ⟨false, 0, 0⟩) (hc0 : c.coeff ≠ 0) :
    decLe (mulDec c a) (mulDec c b) ↔ decLe b a := by
  rw [mulDec_comm c a, mulDec_comm c b]
  exact decLe_mulDec_cancel_neg_right_iff hc hc0

theorem decLt_mulDec_cancel_neg_left_iff {a b c : Dec}
    (hc : decLe c ⟨false, 0, 0⟩) (hc0 : c.coeff ≠ 0) :
    decLt (mulDec c a) (mulDec c b) ↔ decLt b a := by
  constructor
  · intro h
    exact ⟨(decLe_mulDec_cancel_neg_left_iff hc hc0).mp h.1,
      fun hv => h.2 (valEq_mulDec_congr (valEq_refl c) hv).symm⟩
  · intro h
    exact decLt_mulDec_mono_neg_left hc hc0 h

theorem valEq_normalizeDec_negDec (a : Dec) :
    valEq (normalizeDec (negDec a)) (negDec (normalizeDec a)) :=
  valEq_trans (decimal_normalize_preserves_valEq (negDec a))
    (valEq_negDec_iff.mpr (valEq_symm (decimal_normalize_preserves_valEq a)))

/- Coverage-counter model mirroring the differential harness row flags
(`differential/run.py`): a row is executed when it is decidable and
every lane produced a boolean; it counts toward semantic coverage
only when additionally `$ref`-free and mismatch/error-free. The
counters therefore satisfy semantic ≤ executed ≤ decidable ≤ rows
by construction (each predicate refines the previous). -/
structure CovRow where
  decidable : Bool
  lanesBool : Bool
  refFree : Bool
  correct : Bool
deriving DecidableEq

def isExecuted (r : CovRow) : Bool :=
  r.decidable && r.lanesBool

def isSemantic (r : CovRow) : Bool :=
  isExecuted r && r.refFree && r.correct

def decidableCount (rows : List CovRow) : Nat :=
  (rows.filter CovRow.decidable).length

def executedCount (rows : List CovRow) : Nat :=
  (rows.filter isExecuted).length

def semanticCount (rows : List CovRow) : Nat :=
  (rows.filter isSemantic).length

theorem filter_and_length_le {α : Type} (p q : α → Bool) (l : List α) :
    (l.filter (fun a => p a && q a)).length ≤ (l.filter p).length := by
  induction l with
  | nil => simp
  | cons a l ih =>
    cases hp : p a <;> cases hq : q a <;>
      simp [List.filter_cons, hp, hq] <;> omega

theorem semanticCount_le_executedCount (rows : List CovRow) :
    semanticCount rows ≤ executedCount rows := by
  unfold semanticCount executedCount isSemantic
  exact Nat.le_trans (filter_and_length_le _ _ rows) (filter_and_length_le _ _ rows)

theorem executedCount_le_decidableCount (rows : List CovRow) :
    executedCount rows ≤ decidableCount rows := by
  unfold executedCount decidableCount isExecuted
  exact filter_and_length_le _ _ rows

theorem decidableCount_le_length (rows : List CovRow) :
    decidableCount rows ≤ rows.length :=
  List.length_filter_le _ _

theorem coverage_chain (rows : List CovRow) :
    semanticCount rows ≤ executedCount rows ∧
      executedCount rows ≤ decidableCount rows ∧
      decidableCount rows ≤ rows.length :=
  ⟨semanticCount_le_executedCount rows,
    executedCount_le_decidableCount rows,
    decidableCount_le_length rows⟩

theorem gateOk_counters_chain {rows : List CovRow} {baseline : Bool}
    (h : gateOk (decidableCount rows) (executedCount rows) (semanticCount rows)
      baseline = true) :
    0 < semanticCount rows ∧ semanticCount rows ≤ executedCount rows ∧
      executedCount rows ≤ decidableCount rows := by
  have hcov := gateOk_implies_coverage h
  exact ⟨hcov.2.2.1, semanticCount_le_executedCount rows,
    executedCount_le_decidableCount rows⟩


end TbaSchema

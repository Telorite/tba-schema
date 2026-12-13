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

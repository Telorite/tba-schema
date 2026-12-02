-- SPDX-License-Identifier: MIT
/- Draft mathematical vocabulary; not extracted Rust and not Telegram facts. -/
namespace TbaSchema

inductive FactState (α : Type) where
  | present (value : α)
  | explicitlyAbsent (justification : String)
  | unknown (reason : String)
  | notApplicable

def HasEvidence {α : Type} : FactState α → Prop
  | .present _ => True
  | .explicitlyAbsent _ => True
  | .unknown _ => False
  | .notApplicable => False

theorem unknown_not_absent {α : Type} (reason justification : String) :
    (FactState.unknown reason : FactState α) ≠ .explicitlyAbsent justification := by
  intro h
  cases h

theorem unknown_has_no_evidence {α : Type} (reason : String) :
    ¬ HasEvidence (FactState.unknown reason : FactState α) := by
  intro h
  exact h

end TbaSchema

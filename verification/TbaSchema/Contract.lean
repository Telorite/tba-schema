-- SPDX-License-Identifier: MIT
/- Abstract wire-domain vocabulary only. No accepted fields or methods. -/
namespace TbaSchema

inductive WirePresence (α : Type) where
  | absent
  | nullValue
  | value (x : α)

structure PresenceRule where
  required : Bool
  nullable : Bool

def Admits {α : Type} (rule : PresenceRule) : WirePresence α → Prop
  | .absent => rule.required = false
  | .nullValue => rule.nullable = true
  | .value _ => True

theorem required_rejects_absence {α : Type} (nullable : Bool) :
    ¬ Admits ⟨true, nullable⟩ (WirePresence.absent : WirePresence α) := by
  intro h
  cases h

theorem optional_nonnullable_rejects_null {α : Type} :
    ¬ Admits ⟨false, false⟩ (WirePresence.nullValue : WirePresence α) := by
  intro h
  cases h

theorem optional_nonnullable_accepts_absence {α : Type} :
    Admits ⟨false, false⟩ (WirePresence.absent : WirePresence α) := by
  rfl

end TbaSchema

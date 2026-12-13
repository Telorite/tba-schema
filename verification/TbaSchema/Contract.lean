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

/- Abstract object-graph resolution model: an object is a `(name, refs)`
pair over Nat ids, mirroring the resolver's no-dangling-reference rule
(every referenced name must be a declared object). Draft vocabulary
only — no claim about the Rust resolver's internals. -/
abbrev ObjGraph := List (Nat × List Nat)

def graphNames (objs : ObjGraph) : List Nat :=
  objs.map Prod.fst

def Resolvable (objs : ObjGraph) : Prop :=
  ∀ o ∈ objs, ∀ r ∈ o.2, r ∈ graphNames objs

theorem resolvable_iff_exists {objs : ObjGraph} :
    Resolvable objs ↔
      ∀ o ∈ objs, ∀ r ∈ o.2, ∃ oo ∈ objs, oo.1 = r := by
  constructor
  · intro h o ho r hr
    have hr' := h o ho r hr
    simp only [graphNames, List.mem_map] at hr'
    obtain ⟨oo, hoo, hfst⟩ := hr'
    exact ⟨oo, hoo, hfst⟩
  · intro h o ho r hr
    obtain ⟨oo, hoo, hfst⟩ := h o ho r hr
    simp only [graphNames, List.mem_map]
    exact ⟨oo, hoo, hfst⟩

theorem resolvable_of_no_refs {objs : ObjGraph}
    (h : ∀ o ∈ objs, o.2 = []) : Resolvable objs := by
  intro o ho r hr
  rw [h o ho] at hr
  simp at hr

theorem resolvable_append {a b : ObjGraph}
    (ha : Resolvable a) (hb : Resolvable b) : Resolvable (a ++ b) := by
  intro o ho r hr
  rw [List.mem_append] at ho
  simp only [graphNames, List.map_append, List.mem_append, List.mem_map]
  rcases ho with hoa | hob
  · have hr' := ha o hoa r hr
    simp only [graphNames, List.mem_map] at hr'
    obtain ⟨oo, hoo, hfst⟩ := hr'
    exact Or.inl ⟨oo, hoo, hfst⟩
  · have hr' := hb o hob r hr
    simp only [graphNames, List.mem_map] at hr'
    obtain ⟨oo, hoo, hfst⟩ := hr'
    exact Or.inr ⟨oo, hoo, hfst⟩

theorem resolvable_subset_closed {objs sub : ObjGraph}
    (hres : Resolvable objs) (hsub : ∀ o ∈ sub, o ∈ objs)
    (hcover : ∀ n ∈ graphNames objs, n ∈ graphNames sub) :
    Resolvable sub := by
  intro o ho r hr
  exact hcover r (hres o (hsub o ho) r hr)

end TbaSchema

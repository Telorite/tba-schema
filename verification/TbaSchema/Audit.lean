-- SPDX-License-Identifier: MIT
import TbaSchema

#print axioms TbaSchema.unknown_not_absent
#print axioms TbaSchema.unknown_has_no_evidence
#print axioms TbaSchema.required_rejects_absence
#print axioms TbaSchema.optional_nonnullable_rejects_null
#print axioms TbaSchema.optional_nonnullable_accepts_absence
#print axioms TbaSchema.decimal_zero_valEq
#print axioms TbaSchema.decimal_normalize_preserves_valEq
#print axioms TbaSchema.decimal_normalize_coeff_irreducible
#print axioms TbaSchema.gateOk_implies_coverage
#print axioms TbaSchema.not_gateOk_of_zero_semantic
#print axioms TbaSchema.valEq_symm
#print axioms TbaSchema.decimal_normalize_idempotent
#print axioms TbaSchema.coverage_chain
#print axioms TbaSchema.gateOk_counters_chain
#print axioms TbaSchema.valEq_zero_iff_coeff_zero
#print axioms TbaSchema.normalizeDec_eq_zero_iff
#print axioms TbaSchema.zero_case_uniqueness
#print axioms TbaSchema.normalized_unique
#print axioms TbaSchema.normalizeDec_unique
#print axioms TbaSchema.normalizeDec_eq_iff_valEq
#print axioms TbaSchema.resolvable_iff_exists
#print axioms TbaSchema.resolvable_of_no_refs
#print axioms TbaSchema.resolvable_append
#print axioms TbaSchema.resolvable_subset_closed

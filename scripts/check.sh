#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
export CARGO_NET_OFFLINE=true
export RUSTUP_AUTO_INSTALL=0
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
(cd verification
  # Lexical guard is only a supplement to kernel checking and axiom audit.
  if grep -REn '\b(sorry|admit|axiom)\b' TbaSchema --include='*.lean'; then
    echo 'Forbidden proof escape or axiom declaration; review required' >&2
    exit 1
  fi
  lake build
  audit=$(lake env lean TbaSchema/Audit.lean)
  printf '%s\n' "$audit"
  if grep -q 'sorryAx' <<< "$audit"; then
    echo 'Forbidden sorryAx in axiom audit' >&2
    exit 1
  fi
  for theorem in unknown_not_absent unknown_has_no_evidence required_rejects_absence optional_nonnullable_rejects_null optional_nonnullable_accepts_absence not_gateOk_of_zero_semantic valEq_symm resolvable_subset_closed decLt_irrefl negDec_negDec coeff_ne_zero_of_mulDec_coeff_ne_zero; do
    grep -Fx "'TbaSchema.$theorem' does not depend on any axioms" <<< "$audit" >/dev/null
  done
  # Decimal/gate theorems proved via simp/omega/core lemmas depend on
  # Lean's standard axioms; allow exactly that standard set (never
  # sorryAx, checked above), nothing else.
  for theorem in decimal_zero_valEq decimal_normalize_preserves_valEq decimal_normalize_coeff_irreducible decimal_normalize_idempotent gateOk_implies_coverage coverage_chain gateOk_counters_chain valEq_zero_iff_coeff_zero normalizeDec_eq_zero_iff zero_case_uniqueness normalized_unique normalizeDec_unique normalizeDec_eq_iff_valEq resolvable_iff_exists resolvable_of_no_refs resolvable_append decLe_refl decLe_antisymm_valEq valEq_decLe decLe_total decLe_trans decLe_normalizeDec_iff trichotomy_dec decLt_trans decLt_normalizeDec_iff valEq_negDec_iff decLe_negDec_iff decLt_negDec_iff normalizeDec_negDec_of_coeff_ne_zero numPow_mulDec denPow_mulDec coeff_ne_zero_of_valEq coeff_eq_zero_of_valEq valEq_mulDec_congr valEq_normalizeDec_mulDec normalizeDec_mulDec_normalized mulDec_one_right mulDec_comm mulDec_assoc valEq_mulDec_zero_right mulDec_one_left valEq_mulDec_zero_left valEq_rescale addDec_comm valEq_addDec_zero_right valEq_addDec_zero_left valEq_addDec_neg_self valEq_addDec_congr valEq_normalizeDec_addDec normalizeDec_addDec_normalized decLe_mulDec_mono decLe_addDec_mono_right decLe_addDec_mono_left valEq_addDec_assoc valEq_mulDec_addDec_distrib negDec_mulDec valEq_negDec_addDec valEq_addDec_negDec_left decLe_mulDec_mono_left valEq_mulDec_addDec_distrib_left valEq_subDec_self decLe_subDec_zero_iff decLe_subDec_mono_right decLe_subDec_mono_left_rev valEq_subDec_subDec valEq_addDec_subDec valEq_addDec_cancel_right decLt_addDec_mono_right scaledPair_fst_ne_zero valEq_mulDec_cancel_right decLt_mulDec_mono_right valEq_addDec_cancel_left decLt_addDec_mono_left valEq_mulDec_cancel_left decLt_mulDec_mono_left mulDec_negDec_right decLe_mulDec_mono_neg_right decLt_mulDec_mono_neg_right decLt_subDec_mono_right decLt_subDec_mono_left_rev valEq_addDec_addDec_negDec_right decLe_addDec_cancel_right_iff decLe_addDec_cancel_left_iff decLe_subDec_cancel_right_iff decLt_addDec_cancel_right_iff decLt_addDec_cancel_left_iff decLt_subDec_cancel_right_iff decLe_subDec_cancel_left_iff valEq_normalizeDec_subDec normalizeDec_subDec_normalized decLt_subDec_cancel_left_iff decLe_mulDec_cancel_right_iff decLt_mulDec_cancel_right_iff decLe_mulDec_cancel_left_iff decLt_mulDec_cancel_left_iff decLe_mulDec_cancel_neg_right_iff decLt_mulDec_cancel_neg_right_iff decLe_mulDec_mono_neg_left decLt_mulDec_mono_neg_left decLe_mulDec_cancel_neg_left_iff decLt_mulDec_cancel_neg_left_iff valEq_normalizeDec_negDec; do
    line=$(grep -F "'TbaSchema.$theorem'" <<< "$audit")
    if ! grep -Eq "does not depend on any axioms|depends on axioms: \[(propext|Classical.choice|Quot.sound)(, (propext|Classical.choice|Quot.sound))*\]" <<< "$line"; then
      echo "unexpected axiom dependence for $theorem: $line" >&2
      exit 1
    fi
  done
)

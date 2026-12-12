# Lean verification

Pinned bootstrap: Lean 4.19.0, no Mathlib or Aeneas dependencies. These are abstract draft definitions, not an accepted Telegram contract. All ten theorem sources were built and checked; six are axiom-free and the other four depend only on Lean's standard axioms (`propext`/`Classical.choice`/`Quot.sound` subsets, enforced by the two-tier audit in `scripts/check.sh`; `sorryAx` is forbidden). `Numeric.lean` models the exact-decimal canonicalization rules (zero mantissa is value-equal to zero for every exponent; trailing-zero normalization preserves the exact scaled value and leaves an irreducible coefficient) and the non-vacuous gate-accounting rule (success implies positive decidable/executed/semantic denominators). This is not a proof of Rust semantics or Telegram behavior. `../docs/verification.md` lists V01–V08 and the trust boundary. The P0 Aeneas spike could extract LLBC from actual Rust source but both tested Aeneas translations failed. Hax `legacy-lean` is pinned for research, but its offline dependency/license audit is incomplete and the backend was not run; no generated output is represented as a source-linked proof. See `../docs/p0-report.ru.md`.

```sh
lake build
lake env lean TbaSchema/Audit.lean
```

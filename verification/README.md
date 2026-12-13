# Lean verification

Pinned bootstrap: Lean 4.19.0, no Mathlib or Aeneas dependencies. These are abstract draft definitions, not an accepted Telegram contract. All twenty-four audited theorems were built and checked; eight are axiom-free and the other sixteen depend only on Lean's standard axioms (`propext`/`Classical.choice`/`Quot.sound` subsets, enforced by the two-tier audit in `scripts/check.sh`; `sorryAx` is forbidden). `Contract.lean` also models object-graph resolution (no dangling references; closure under append and covered subsets). `Numeric.lean` models the exact-decimal canonicalization rules (zero mantissa is value-equal to zero for every exponent; trailing-zero normalization preserves the exact scaled value, leaves an irreducible coefficient, is idempotent, and is a canonical representative of the value-equality classes), the non-vacuous gate-accounting rule (success implies positive decidable/executed/semantic denominators), and the coverage-counter chain (semantic ≤ executed ≤ decidable ≤ rows, mirroring the differential harness row flags). This is not a proof of Rust semantics or Telegram behavior. `../docs/verification.md` lists V01–V08 and the trust boundary. The P0 Aeneas spike could extract LLBC from actual Rust source but both tested Aeneas translations failed. Hax `legacy-lean` is pinned for research, but its offline dependency/license audit is incomplete and the backend was not run; no generated output is represented as a source-linked proof. See `../docs/p0-report.ru.md`.

```sh
lake build
lake env lean TbaSchema/Audit.lean
```

# Lean verification

Pinned bootstrap: Lean 4.19.0, no Mathlib or Aeneas dependencies. These are abstract draft definitions, not an accepted Telegram contract. All five theorem sources were built and checked; `Audit.lean` reports no axioms for them. This is not a proof of Rust semantics or Telegram behavior. `../docs/verification.md` lists V01–V08 and the trust boundary. The P0 Aeneas spike could extract LLBC from actual Rust source but both tested Aeneas translations failed. Hax `legacy-lean` is pinned for research, but its offline dependency/license audit is incomplete and the backend was not run; no generated output is represented as a source-linked proof. See `../docs/p0-report.ru.md`.

```sh
lake build
lake env lean TbaSchema/Audit.lean
```

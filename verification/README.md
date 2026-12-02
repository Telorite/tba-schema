# Lean verification

Pinned bootstrap: Lean 4.19.0, no Mathlib or Aeneas dependencies. These are abstract draft definitions, not an accepted Telegram contract. The five theorem sources are unexecuted in the archive generation environment. `Audit.lean` prints axiom dependencies; the check script requires all five to report no axioms. Future audit allowlists require a recorded decision. `docs/verification.md` lists V01–V08 and the trust boundary. Aeneas integration is pending P0 compatibility/reuse decisions; no copied Rust semantics or generated output masquerading as source-linked proof.

```sh
lake build
lake env lean TbaSchema/Audit.lean
```

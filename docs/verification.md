# Proof ledger (bootstrap)

The canonical accepted contract will be Lean, but no Telegram facts are accepted yet. `verification/TbaSchema` has draft definitions only. All five theorem statements await actual Lean execution (two theorems in Evidence, three in Contract). The theorem vocabulary is not Aeneas output or proof of the Rust types. `Audit.lean` reports axiom dependencies. CI checks the five named bootstrap theorems for an empty axiom set; future theorem coverage and allowlist must be explicitly extended.

| Obligation | Meaning | Status |
|---|---|---|
| V01 | Normalization idempotence / semantic preservation | Not implemented |
| V02 | Roundtrip on expressible domain, explicit loss otherwise | Not implemented |
| V03 | Sound supported semantic comparison; unknown never equal by default | Not implemented |
| V04 | Range, overflow, presence and nullability | Draft abstract presence lemmas only; not verified |
| V05 | Discriminator classification / ownership / fallback | Not implemented |
| V06 | Wire/reference codec roundtrip | Not implemented |
| V07 | Actual Rust lowering refinement | Not implemented |
| V08 | Compact codec properties | Out of MVP |

TCB: Lean kernel and reviewed definitions; future trusted extraction pipeline (Aeneas + Charon/toolchain, pins pending); external parsing/serialization, C++ frontend, networking, credentials, actual server and finite experiments are separate trust boundaries. No theorem proves the closed cloud backend correct. No axioms or proof escapes in project proof source without explicit approval; no manually copied stand-ins for source-linked extraction.

B008: independent executable validators and spec-derived golden fixtures are additional empirical checks. Do not treat agreement as theorem evidence. Keep Lean reference predicates independent of Rust/library lowering, and track shared extraction/toolchain TCB. No change to V01–V08 proof status.

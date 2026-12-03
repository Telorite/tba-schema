# Proof ledger (bootstrap)

The canonical accepted contract will be Lean, but no Telegram facts are accepted yet. `verification/TbaSchema` has draft definitions only. The five bootstrap theorems (two in Evidence, three in Contract) were built and checked with Lean 4.19.0; `Audit.lean` reports that none depends on axioms. They were rechecked with Nix-store Lean 4.35.0 on 2026-12-03, also passing the build and axiom audit; the project toolchain pin remains 4.19.0. These prove only the abstract draft model. They are not Aeneas output and do not prove the Rust types or Telegram behavior. `docs/p0-report.ru.md` records the checks and the separate failed source-linked Aeneas spike.

| Obligation | Meaning | Status |
|---|---|---|
| V01 | Normalization idempotence / semantic preservation | Not implemented |
| V02 | Roundtrip on expressible domain, explicit loss otherwise | Not implemented |
| V03 | Sound supported semantic comparison; unknown never equal by default | Not implemented |
| V04 | Range, overflow, presence and nullability | Abstract presence/nullability lemmas Lean-checked; concrete ranges/overflow and Rust refinement not established |
| V05 | Discriminator classification / ownership / fallback | Not implemented |
| V06 | Wire/reference codec roundtrip | Not implemented |
| V07 | Actual Rust lowering refinement | Not implemented |
| V08 | Compact codec properties | Out of MVP |

TCB: Lean kernel and reviewed definitions; a future trusted extraction pipeline would include Aeneas + Charon/toolchain (actual-source translation is currently blocked); external parsing/serialization, C++ frontend, networking, credentials, actual server and finite experiments are separate trust boundaries. Hax's documented recommended Lean path shares Charon/Aeneas; its direct `legacy-lean` source is pinned at `7e86dc5…` for research but remains unbuilt/untested because offline dependency resolution and license audit are incomplete. No theorem proves the Rust crate, closed cloud backend or Telegram contract correct. No axioms or proof escapes in project proof source without explicit approval; no manually copied stand-ins for source-linked extraction.

B008: independent executable validators and spec-derived golden fixtures are additional empirical checks. Do not treat agreement as theorem evidence. Keep Lean reference predicates independent of Rust/library lowering, and track shared extraction/toolchain TCB. The differential results do not advance V01–V08; the limited V04 status above reflects only the checked abstract bootstrap lemmas, not concrete numeric semantics or Rust refinement.

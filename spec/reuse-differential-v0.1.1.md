# Specification addendum — reuse and independent implementations

Authority: maintainer request to minimize own code and cross-check independent implementations. Supplements the unchanged `project-v0.1.ru.md`; supersedes only zero-dependency bootstrap policy and extends P0/P1 testing. No accepted Telegram facts are changed.

- Production path Rust-first; third-party oracles may use other languages, test-time only. Reuse-first, no speculative dependency pile or homegrown generic parsers/solvers. Every dependency decision is auditable.
- Define operation/domain and input semantics before choosing a pair. Preserve raw inputs and per-engine evidence; distinguish sources, implementation independence and shared dependencies. Compare independent implementations at equivalent semantic boundaries. Agreement is finite test evidence only, not a proof or a vote.
- Pairwise differences plus independent normative expected results; identify errors and incomplete coverage separately. Minimize and retain failures per incident. No silent suppression or auto-selection of winner. For observable Telegram discrepancies original spec still requires authorized real API experiment and review.
- Candidate pairs and pin status: `../inventory/dependencies.toml`. Detailed gate and corpus protocol: `../docs/differential.md`.
- Bootstrap executes research on synthetic JSON Schema Draft 7 only; target OpenAPI dialect selection, AST and docs extraction remain P0. No automatic import into accepted Lean contract. Source-linked proofs remain mandatory for project-owned semantic logic. Third-party implementations are explicit trust boundaries.

# Ledger — tba-schema independent Bot API contract compiler

Persistent task/decision/evidence ledger. Reconstructed from PR #6
history (`feat/cpp-provider`) and the round-3 review. Update this file
on every cycle; never rewrite pushed history.

## Invariants (non-negotiable)

1. No majority voting between sources. Docs/OpenAPI/SDK may inherit
   the same error.
2. Compare semantics, not text.
3. `Unknown != Absent`. Unextracted information is not absence of a
   constraint.
4. Every divergency carries provenance + classification; absence of
   evidence is never Equal/NotApplicable without a proof.
5. Parsing, normalization, comparison, generation are independent
   stages. Each Equal/NotApplicable verdict must be backed by a
   checkable evidence object (proven/heuristic/unknown are distinct).
6. Next Bot API release should process almost automatically.

## Workflow (every task)

1. Define invariants, plan, acceptance criteria (this ledger).
2. Independent subagent reviews the plan BEFORE implementation.
3. Implement.
4. Two independent subagents review the result in parallel:
   (a) architecture/soundness, (b) bugs/counterexamples/regressions.
   Reviewers read code and run tests themselves.
5. Fix remarks; repeat review until both PASS. Disputes resolved by
   experiment, not by assertion.
6. Update ledger/tests/artifacts/docs, then commit.

Heavy builds: sequential through
`/home/chechulin/Projects/_audits/memory-20261211/with-heavy`
(Cargo -j2 inside). No push without explicit instruction. No upstream
issues/PRs without approval. PR #7 branch (`ci/parser-roadmap`) is not
ours to modify.

## Current verified state (2026-12-11)

- PR #6 @ `c20dc7b` pushed, CI green (differential + offline-checks).
- Local commits on top: `9aa4ef8` (round-2 evidence tightening,
  verified PASS), `b3e606f` (typed-evidence round-1: attestation v1,
  ValueOrigin v1, per-branch TL, numeric guards) — **verifier FAIL**
  (no regenerated IR/diff in commit; `ser_array_match` global leak;
  corpus duplicates; dead code in run.py), followed by uncommitted
  fixes (per-method ser_array, corpus dedupe, dead-code removal,
  regenerated IR/diff) awaiting re-verification.
- Metrics at `9aa4ef8`: tl_field_types 146/0/35/13NA,
  tl_schema 115/75/4NA (73 transformation-evidenced, 2 never-read),
  return_type 191/2/1, multipart 177/6/11, objects 426/426,
  manual 2345/0, tests 49, mutations 54/54, 0 false Equal in repeated
  independent replications.
- Upstream drafts 001-004 in `research/p0/cpp/upstream-issues/`,
  master-verified (master == pinned 5df614c), NOT filed.

## Stage 1 — extractor + IR + evidence layer (active)

| # | Task | Acceptance | Status |
|---|------|-----------|--------|
| S1.1 | Regenerate IR/diff in commit; per-method `ser_array_match`; corpus dedupe; remove dead run.py defs | Verifier FAIL items closed; 0 unjustified flips | implemented, awaiting re-verification |
| S1.2 | Typed Evidence/Proof layer + independent checker: every Equal/NA carries a checkable evidence object (proven/heuristic/unknown separated) | evidence types in comparator; heuristic matches never produce Equal; checker validates evidence objects independently of verdict logic | plan review pending |
| S1.3 | Positive completeness attestation per method/property/branch (not global boolean): unknown helper, missing definition, unresolved call/origin block the corresponding proofs | attestation fields in IR; gates consume them; synthetics for blocked cases | plan review pending |
| S1.4 | ValueOrigin soundness: ProvenIndependent only with assignment-level proof (member access alone is NOT proof); Unknown blocks non-forwarding | extractor emits origin enum; comparator NA requires ProvenIndependent for every field | plan review pending |
| S1.5 | Structural array/union proofs: array via TL vector fields or serializer store shape bound to the specific element/branch; name plurality stays heuristic-only | no name-only array Equal; synthetics per defect | partially done (ser_array_match is name-bound) |
| S1.6 | Exact numeric semantics: arbitrary-precision parsing end-to-end (no f64/float round-trip), exponent forms, bounds beyond i128 explicit Unsupported, $ref/composed schemas, patternProperties semantics | differential corpus incl. official Draft7 suite subset pinned; oracle Unsupported instead of wrong bool on uncovered semantics | partially done |
| S1.7 | Official JSON Schema Test Suite Draft 7 pinned as independent corpus (vendored subset with provenance, no live fetch in CI) | corpus in fixtures with source commit recorded; harness runs it offline | not started |
| S1.8 | Property-based + metamorphic tests of evidence rules themselves (not only verdicts); vacuous-pass exclusion; duplicates exclusion | generators + metamorphic relations in test suites | partially (seeded generative + metamorphic exist for extractor; evidence-rule property tests pending) |
| S1.9 | Independent cross-check HTML/C++/TDLib/legacy JSON/SDK/OpenAPI with provenance (derived sources are not independent oracles) | source-independence matrix recorded; SDK/OpenAPI compared as downstream artifacts only | not started |

## Stage 2 — reproducibility (queued after S1)

- Full-extraction CI: pinned HTML, C++, TDLib, Clang, Rust, lockfiles,
  hashes. No silent clang skip in CI (`TBA_CPP_REQUIRE_CLANG=1` set by
  PR #7 workflow owner; code support landed on PR #6).
- Determinism, cache invalidation, artifact freshness audits.

## Stage 3 — Teloxide codegen (queued; main practical result)

- Study old generator in teloxide-fork: inputs, manual overrides,
  generated files. Fix baseline.
- Independent lowering interfaces + separate Rust backend; frontend
  must not depend on the SDK.
- Generate types/methods/payloads/response types/unions/serde/
  optional/default/const/multipart/setters/Requester API/docs.
  Preserve manual implementations + public compatibility; typed
  overrides with semantic-loss diagnostics.
- Compare old vs new codegen (Rust AST, public API, wire semantics,
  tests); classify every difference; no silent BC breaks; separate
  migration PR without merge.

## Stage 4 — release automation (queued)

- New-version detectors (HTML/C++/TDLib), snapshots, re-extraction,
  semantic diff, compatibility report, Teloxide update candidate.
  Historical versions checked; no automatic baseline acceptance.

## Deferred explicitly

- Mock server, permissions/state model, TL/MTProto — after active
  queue. P0-07 gate NOT lifted.

## Decisions log

- 2026-12-11: Round-3 review rejected "stricter heuristics called
  proofs" — evidence must be typed and checkable (this ledger +
  S1.2-S1.5). Global blacklist completeness replaced by positive
  attestation (v1 landed, per-method/per-property refinement in S1.3).
- 2026-12-11: Round-2 (c20dc7b) evidence tightening accepted as
  checkpoint, not closure; tl_field_types partial-comparison
  downgrades (35) are correct-directional.

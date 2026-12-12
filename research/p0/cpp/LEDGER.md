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
- Local stack on top of `c20dc7b`, pushed to PR #6 after dual
  independent PASS at `2d33854`: `9aa4ef8` (round-2 tightening),
  `b3e606f`+`e621612` (attestation, per-branch TL, numeric,
  regen-in-commit), `765524d` (Review A/B round-1: member-origin
  soundness, direct-gated NA, exact numeric lane, td_api rewrite),
  `c5a53ec` (round-2: block-aware NA, TL stem removal,
  sentinel collisions, diagnostic consts), `04fe1c0` (round-3:
  arity-block, arg_literal choke point, path-free typesigs),
  `2d33854` (round-4: inline gate sentinel leak).
- Metrics at `9aa4ef8`: tl_field_types 146/0/35/13NA,
  tl_schema 115/75/4NA (73 transformation-evidenced, 2 never-read),
  return_type 191/2/1, multipart 177/6/11, objects 426/426,
  manual 2345/0, tests 49, mutations 54/54, 0 false Equal in repeated
  independent replications.
- Upstream drafts 001-004 in `research/p0/cpp/upstream-issues/`,
  master-verified (master == pinned 5df614c), NOT filed.

## Stage 1 — extractor + IR + evidence layer (active)

Plan reviewed independently (2026-12-11) before implementation.
Key findings incorporated below; verdict drops expected and
pre-recorded so they are not later "fixed back":
- Heuristic credits currently counted as compared in
  tl_field_types (named_converter substring, any-get_*
  converter read, id_conversion, enum-like) must become
  Heuristic evidence and cannot alone yield Equal.
- return_type Equal must require per-branch structural
  evidence; name/callback/TL-name matches are Heuristic.
  Expected: return Equal 192 -> ~60-110 retained under
  dispatched-chain proof (112 scalar credits depend on
  answer_kinds binding clarity).
- IR already flattens provenance (gate_fields,
  converted_fields, full_mode_serializers, answer_kinds
  are bare name lists; downstream union discards origin).
  Comparator-only evidence cannot re-derive what the IR
  discarded -> extractor IR enrichment is required and
  must batch with S1.3/S1.4 in ONE regeneration.
- Order: (1) comparator evidence skeleton + heuristic
  downgrades, (2) extractor batch (typed ValueOrigin with
  member-store tracing, per-method attestation struct,
  dump-failure diagnostics, dispatch_edges/
  callback_answers/serializer-element facts) + one regen,
  (3) structural proofs on new edges, (4) numeric
  Unsupported protocol (oracle + both runners), (5)
  official Draft7 suite verbatim subset, (6) property/
  metamorphic tests of evidence rules, (7) independence
  matrix.
- Accepted cost: getMyDefaultAdministratorRights NA likely
  becomes Unknown once member-origin proof is sound
  (my_id_ store census is cross-dump). That is correct.
- Checker must be a separate binary re-deriving from raw
  IR facts (no shared comparator helpers); evidence
  objects reference IR facts, never comparator conclusions.
  Legacy `status` (agree/agree-downstream) must be
  evidence-gated or deprecated in the same pass.


| # | Task | Acceptance | Status |
|---|------|-----------|--------|
| S1.1 | Regenerate IR/diff in commit; per-method `ser_array_match`; corpus dedupe; remove dead run.py defs | Verifier FAIL items closed; 0 unjustified flips | **verified PASS both reviewers (2d33854)** |
| S1.2 | Typed Evidence/Proof layer + independent checker: every Equal/NA carries a checkable evidence object (proven/heuristic/unknown separated) | evidence types in comparator; heuristic matches never produce Equal; checker validates evidence objects independently of verdict logic | step 1 downgrades done+pushed (aa8bd26..c99e7b8 restored stack, dual-PASS): tl/type/multipart/return heuristic credits -> Unknown; typed evidence objects landed for argument properties + independent check_evidence binary (20,280 corpus properties validated, mutation-tested); method-assessment evidence landed (multipart/return predicates checked; tl selection/compat deferred to S1.5); soundness layers kept distinct: (i) IR-relative checker predicates (matrix+predicates+inventory vs documented/observed IR), (ii) provenance completeness (per-method attestation, typed origins - S1.3/S1.4), (iii) source-level soundness (extractor fidelity to C++ - specimens/differential). Checker green at layer (i) never implies (ii)/(iii). Helper-kind overload identity (name-keyed today, 0 collisions in corpus) is S1.4 package; numeric i64 checker predicates are S1.6 |
| S1.3 | Positive completeness attestation per method/property/branch (not global boolean): unknown helper, missing definition, unresolved call/origin block the corresponding proofs | attestation fields in IR; gates consume them; synthetics for blocked cases | plan review pending |
| S1.4 | ValueOrigin soundness: ProvenIndependent only with assignment-level proof (member access alone is NOT proof); Unknown blocks non-forwarding | extractor emits origin enum; comparator NA requires ProvenIndependent for every field | plan review pending |
| S1.5 | Structural array/union proofs + dispatch-bound evidence: array via TL vector fields or serializer store shape bound to the specific element/branch; full-mode/any-true provenance bound to the dispatched construction (positional mode arg, not any-true-in-closure); name plurality stays heuristic-only | no name-only array Equal; any-true Equal path retired or dispatch-bound; synthetics per defect | partial: tl_array_structural restricted to dispatched primaries (callback extension dropped, 0-flip ablation); ser_array_match store-shape structural but element attribution name-bound (1 sole-reliant verdict: getUpdates); **26 former any-true Equals now Unknown/heuristic** (24 JsonMessage need_reply + getChat/getMe genuine mode) pending dispatch-bound provenance - recorded Stage-1.5 debt, never described as mode proof |
| S1.6 | Exact numeric semantics: arbitrary-precision parsing end-to-end (no f64/float round-trip), exponent forms, bounds beyond i128 explicit Unsupported, $ref/composed schemas, patternProperties semantics | differential corpus incl. official Draft7 suite subset pinned; oracle Unsupported instead of wrong bool on uncovered semantics | synthetic hardening done (comparator simulation incl. uniqueItems >15 hash model, saturating exponents/zero mantissas, non-conjunctive/exclusive-wide gates, additionalItems tuple guards, Rust Draft 7 pin, separate support/official accounting, corpus SHA baseline + schema-aware traversal); 104-row synthetic gate (52 decidable / 52 Unsupported) |
| S1.7 | Official JSON Schema Test Suite Draft 7 pinned as independent corpus (vendored subset with provenance, no live fetch in CI) | corpus in fixtures with source commit recorded; harness runs it offline | vendored slice done: `fixtures/official/draft7.json` from suite commit e2a68a15 (698 groups/2927 instances accounted; 285/972 included, exclusions by reason; raw numeric tokens preserved, duplicate keys rejected, expected verbatim); `differential/run_official.py` validates pinned hash/summary and executes 3 lanes fully offline (954 decidable executed/semantic, 18 Unsupported recorded: 8 fast nested-$id limitation, 9 float multipleOf, 1 numeric-domain; 0 decidable mismatch/error/incomplete); CI runs the full official three-lane gate offline and uploads its report; `research/coverage-ledger.json` records every unsupported boundary (group ids, reasons, evidence) and the runner fails closed on ledger/support/coverage drift. Remaining: expand per-keyword baselines/fuzz, C++ extraction audit slices |
| S1.8 | Property-based + metamorphic tests of evidence rules themselves (not only verdicts); vacuous-pass exclusion; duplicates exclusion | generators + metamorphic relations in test suites | partially (seeded generative + metamorphic exist for extractor; evidence-rule property tests pending) |
| S1.9 | Independent cross-check HTML/C++/TDLib/legacy JSON/SDK/OpenAPI with provenance (derived sources are not independent oracles) | source-independence matrix recorded; SDK/OpenAPI compared as downstream artifacts only | not started |

## Stage 2 — reproducibility (queued after S1)

- Full-extraction CI: pinned HTML, C++, TDLib, Clang, Rust, lockfiles,
  hashes. No silent clang skip in CI (`TBA_CPP_REQUIRE_CLANG=1` set by
  PR #7 workflow owner; code support landed on PR #6).
- Determinism, cache invalidation, artifact freshness audits.

## Stage 3 — Teloxide codegen (started; main practical result)

- First IR-driven slice landed: `src/contract.rs` (resolve/validate
  documented IR into a target-neutral contract) + `src/codegen.rs`
  (structured lowering, cycle-aware boxing, Teloxide-flavoured serde
  backend) + `tba-codegen` CLI. Full 10.5.0 IR generates a compiling
  experimental crate deterministically; see `docs/codegen.md` for the
  IR expressiveness audit and unsupported boundaries (10 unknown-kind
  objects as placeholders, untagged unions without discriminator
  extraction, multipart/Requester not yet lowered).
- Study old generator in teloxide-fork: inputs, manual overrides,
  generated files. Fix baseline.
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

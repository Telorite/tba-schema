# Stage 1 red baseline (test infrastructure only, parser untouched)

> Superseded as a description of current state by "Final re-review
> round outcome" below; kept as the historical Stage-1 record.

Base parser: PR #5 head `672d28d` (pre-stabilization-round-3 fixes are
stashed separately and NOT part of this baseline except where the
committed code already contains them).

## Suites

| Suite | Result on current parser |
| --- | --- |
| semantic_regressions (20) | pass |
| semantic_oracle (6) | pass |
| semantic_holdout (4) | pass |
| semantic_ast_mutations (10) | pass |
| semantic_exports (2) | pass |
| semantic_ast_generative (100k) | **FAIL: 10,781 / 100,000 mismatches** |
| counterexample_minimization_shrinks | pass (failure-preserving shrink verified where a failure exists in first 2000) |

Generative details: 100,000 distinct seeded inputs (asserted
unique), all 10 AST kinds covered ≥1000 each. Top failure classes
(samples): EnumWithSentinel (commas-less "one of 2 or 5" segment not
split on `or` in committed const-enum; sentinel `-1` unsupported),
IntArithmetic parenthesized items joined by `or` without commas,
annotation forms. Every failure is a parser/oracle mismatch against
hand-written `normalize(ast)` expectations — the oracle was not
tuned to the parser.

## Implementation mutation testing

`research/dom-provider/mutation_run.py` applies textual mutants to
scratch copies of the provider and runs the semantic suites:

| Mutant | Detected |
| --- | --- |
| M1 sentinel push removed (all sites) | yes |
| M2 always-const disabled | yes |
| M3 example-clause skip removed | yes |
| M4 by-default disabled | yes |
| M5 quoted numerics dropped from harvest | yes |
| M6 conditional accepted as unconditional default | yes |

6/6 detected. (M1 initially missed because sentinel append existed
in two paths; mutant updated to remove both sites.)

## Known reds carried into Stage 2 (from review rounds)

- Conditional defaults with trailing conditions were fixed in the
  stashed round-3 work; on this baseline they are covered by
  `mutant_trailing_conditional_default_stays_unresolved` (green on
  committed code for the tested phrasing).
- Owner field on diagnostics and md/links export parity are covered
  by `semantic_exports` — currently green only for the tested shapes;
  Stage 2 must keep them green while fixing the remaining classes.

## Not yet covered (honest gaps)

- Generative AST has no Predicate/Modality/Negation variants
  (StrictlyIncreasing covered by oracle/mutation suites only).
- No fuzzing of the HTML tokenizer itself (only prose semantics).
- Minimizer is greedy token deletion, not full ddmin.

## Stage 2 outcome (head 21c4ecc)

> Superseded by the final re-review round below (mutants now 10/10,
> snapshot 196 classified facts).

- Generative oracle: 100,000 unique seeded cases pass (0 mismatches).
- Implementation mutants: 6/6 detected with baseline control and
  compile-vs-test classification (see mutation_run.py output in PR).
- Snapshot diff vs predecessor: 195 facts changed, all classified
  in SEMANTIC-DIFF.md; conditional defaults unresolved (9 fields);
  positive controls intact (209 Bool-default-true, 426/194).

## Final re-review round outcome

- Generative oracle: 101,511 accepted cases covering 100,000
  distinct HTML inputs and 100,000 distinct *normalized* ASTs
  (dedup loop over normalize(ast); 168,524 attempts), 54 distinct
  AST shapes over a 24-kind compositional grammar (negations,
  modalities via field_rules, length/int ranges, compound
  restrictions, code-token forms); 0 mismatches. Diagnostic
  messages (incl. condition direction) are part of the projection.
- Implementation mutants: 10/10 detected (sentinel, always-const,
  example-clause, by-default, quoted-numerics, conditional-default,
  export-diagnostics, condition-direction, type-gate, conflict-kind),
  baseline control PASS, compile-vs-test classification.
- Snapshot vs predecessor: 196 changed facts, all classified in
  SEMANTIC-DIFF.json (0 unclassified); 16 diagnostics added where
  facts were previously dropped silently; positive controls:
  objects 426, methods 194, Bool-default-true 209 -> 210
  (sendPoll.is_anonymous, classified default-captured).
- Remaining documented limits: conditional consts/defaults stay
  prose + diagnostic; facts on Float/Object/Array carriers stay
  prose + diagnostic; RichText sniffing requires the
  "any of the following types" marker. Unquoted enum items that
  are separator/function words (or/and/in/be/...) are outside the
  supported grammar by construction (ambiguous spellings);
  multiword unquoted values are comma-grouped correctly.

## Invariant re-review round 2 outcome

All 17 executed counterexample classes re-fixed at the root
(per-window negation incl. adverbs/contractions, harvest tail
boundaries, and-lists, copula defaults, MinMax type-aware bounds,
field_rules segment locality, RichText exact marker + either gate,
li/ul/div/span inline-kind walks, per-node link fallbacks,
summary arg md/links). Snapshot type facts and diagnostics are
unchanged vs the previous candidate; only summary arg
description_md/links were added. Mutants: 10/10 with updated
markers. Documented remaining limits: DOM
subtree truncation beyond depth 256, element enum/default facts
on Array carriers (diagnosed, kept as prose).

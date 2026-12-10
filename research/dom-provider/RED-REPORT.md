# Stage 1 red baseline (test infrastructure only, parser untouched)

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

- Generative oracle: 100,000 unique seeded cases pass (0 mismatches).
- Implementation mutants: 6/6 detected with baseline control and
  compile-vs-test classification (see mutation_run.py output in PR).
- Snapshot diff vs predecessor: 195 facts changed, all classified
  in SEMANTIC-DIFF.md; conditional defaults unresolved (9 fields);
  positive controls intact (209 Bool-default-true, 426/194).

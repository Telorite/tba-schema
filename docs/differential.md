# Independent differential testing

The unit under test is an operation on a defined domain, not a library name. For every pair declare exact input bytes/dialect, scope, config, supported features, output relation, shared code and expected outcomes. D/O/C remain distinct source evidence; this is a second axis testing extraction/validation implementations on the same input. A mismatch is not source disagreement and requires its own incident. Never majority-vote or infer correctness from agreement. Tests complement Lean, not replace it.

## Runnable bootstrap spike

`fixtures/differential/draft7.json` stores raw schema and instance strings, an independently authored exact Draft 7 boolean (`draft7_expected`), and a separate support classification (`expected`: boolean or `unsupported`). Each lane parses the raw strings separately. The two Python lanes share CPython's JSON parser, Python numeric representation, and the S1.6 support classifier; they use independently implemented validators, so classifier common-mode risk remains explicit. Rust lane uses serde_json arbitrary_precision and pins jsonschema to Draft 7 even when `$schema` is absent (an explicit draft also overrides a conflicting declaration; the runner rejects non-Draft-7 corpus declarations). Corpus is fixed synthetic reviewed Draft 7 only, with `$ref` cases classified Unsupported rather than executed semantically, no format assertions, no default insertion, no network/credentials. Do not feed untrusted arbitrary schemas to fastjsonschema (code generation). For general testing enforce OS sandbox and resource limits. Reference for expectations: https://json-schema.org/draft-07/json-schema-core (instance equality), https://json-schema.org/draft-07/json-schema-validation (const, enum, multipleOf, length, integer, oneOf). No claim that these are accepted Telegram facts.

This three-lane harness and its reports are retained for historical replay. By maintainer direction, Python `jsonschema` is excluded from the forward candidate set; new version checks in this follow-up target `fastjsonschema` and Rust `jsonschema`. Do not delete or reinterpret the old lane's measurements.

Provision explicitly then:

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
# Partial research run, never a successful full gate:
.venv/bin/python differential/run.py --python-only --report artifacts/python-diff.json
```

Exit 0 = full success, 1 = disagreement or golden mismatch, 3 = engine execution error, support-policy violation, or incomplete execution, 4 = partial without mismatches. Missing dependencies/build failures fail before comparison. Reports retain per-engine booleans/errors, input digest and versions, plus separate total/decidable/unsupported/official-known/executed/semantic-coverage/mismatch/error denominators. A boolean on an expected-Unsupported row, or the sentinel on a decidable row, is a support violation rather than an ignored mismatch. Full success also requires non-vacuous decidable, executed and semantic-coverage denominators and no regression against the synthetic-corpus baseline (104 cases / 52 decidable / 52 unsupported / 52 successful semantic rows, plus the pinned corpus SHA-256 over the exact fixture bytes); empty, Unsupported-only, decidable-only, truncated, expectation-flipped or count-preserving replacement corpora exit 3 before mismatch/partial precedence. `semantic_coverage` counts only decidable `$ref`-free rows that every lane executed successfully. Full gate fails if known mismatches reproduce. Do not mark the candidate audit green by omitting these rows. CI runs ordinary bootstrap checks separately from the intentionally strict research gate; a failing candidate gate blocks adoption in the affected domain. The committed historical result is `research/results/differential-synthetic.json`; the runner defaults to a new ignored file under `target/research/` and never overwrites that baseline. Rust binary hash is captured; exact Cargo graph is retained in `Cargo.lock`. Python package pins are not proof of artifact reproducibility.

### S1.6 numeric hardening

Equality is classified by simulating exact decimal equality, Python numeric equality, Rust `cmp::equal`, scalar-`const` epsilon, and `type:integer` conversion over raw tokens. A pair is decidable only when every relevant simulation agrees with exact Draft 7 equality. `uniqueItems` arrays longer than 15 also model jsonschema's `HashedValue` hash partition: exact-equal values with different signed-zero hash contributions are Unsupported (serde normalizes integer `-0` to `0`; float `-0.0` differs).

Zero mantissas are decided before exponent parsing (`0e999` and `0e9223372036854775808` are zero). Nonzero tokens with exponent overflow, non-finite f64 parse, f64 underflow, or magnitude at/above the exact `2^127 - 2^75` band are Unsupported. Bounds/`multipleOf` exact guards apply only conjunctively; numeric bounds under non-conjunctive applicators, `patternProperties`, or `additionalProperties` beside non-empty patterns are Unsupported. `additionalItems` is guarded only with an items tuple and only beyond tuple positions. Exclusive bounds combined with integers outside u64/i64 are Unsupported due to Rust's f64 fallback. Support classification traverses only actual schema positions for bounds/`multipleOf`/equality keywords, so bound-shaped keys inside `const`/`enum`/`default` literals are data; `$ref` is deliberately document-wide because fastjsonschema scans the whole schema document for references and would try to resolve literal `$ref` keys (an external-validator limitation, recorded separately). The synthetic corpus currently has 104 rows (52 decidable, 52 Unsupported; all 104 with exact `draft7_expected`), so support gaps remain visible and are not semantic coverage.

### Official Draft 7 corpus (S1.7 slice)

`fixtures/official/draft7.json` is vendored from JSON-Schema-Test-Suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f` by `differential/generate_official_corpus.py` (explicit provisioning from a clean pinned checkout; CI never fetches it). The generator preserves raw numeric tokens, rejects duplicate JSON object keys, copies upstream expected verdicts verbatim, and accounts every upstream group/instance: 698 groups / 2927 instances total, 285 groups / 972 instances included for Draft 7, with exclusions by reason (incompatible dialect 309 groups, optional subdirectory 77, format-assertion 19, proposals 8). `differential/run_official.py` validates the pinned corpus SHA-256/summary baseline and, in full mode, executes the three pinned lanes with offline resolution only (vendored `externalSchemas`, same-document `$id` bases resolved against nearest parents, recursion through the lane registries; unregistered network access is denied). Full local accounting: 954 decidable instances executed successfully by all lanes, 18 included instances Unsupported for recorded reasons (8 fastjsonschema nested-`$id` fragment-ref limitation, 9 float-form `multipleOf` divisors, 1 numeric-domain token), 0 mismatches/errors/incomplete among decidable cases. Official expected, support, lane verdicts and successful semantic coverage remain separate denominators; per-keyword coverage is reported from schema positions (including `definitions` subtrees). CI runs the full official three-lane gate offline (building the dedicated `_p0_official_suite_oracle`, not the synthetic `schema_oracle` two-line protocol) and uploads `official-draft7-report`; `--validate-only` remains available for integrity/accounting checks without lane execution. Known validator limitations and unsupported boundaries are recorded in the machine-readable `research/coverage-ledger.json`, and the runner fails closed (`baseline_regression`) if the observed unsupported groups/reasons/defect linkage or any ledger coverage denominator (official or synthetic) drifts from that ledger:

```sh
cargo build --locked --offline --example _p0_official_suite_oracle
.venv/bin/python differential/run_official.py \
  --rust-bin target/debug/examples/_p0_official_suite_oracle \
  --report target/research/official-run.json
```

## Dependency re-verification — 2026-12-03

The historical reports remain immutable. The current Python pin is
`fastjsonschema==2.22.3`; upstream changelog 2.22.0 records a fix for comparing
`enum` and `const` values. On the same pinned corpus and official Draft 7 suite,
2.22.3 yielded two synthetic disagreements and, on the suite, 8 execution
errors / 0 mismatches (964 instances ran); the Rust lane still has one mismatch.
The strict gate remains red. Full reports and the exact wheel hash are recorded
in `research/manifests/json-schema-draft7.toml`. DIFF-001–009 remain open; the
new version's changed outcomes are evidence for review, not incident
dispositions.

### Upstream source re-verification — 2026-12-03

The re-run used `fastjsonschema` release `v2.22.3` (`9d3f5ee…`) and upstream
master (`5902aeb…`) against the same pinned suite. Before any local patch, the
release failed three of ten focused `$ref` groups; master failed only the URN
nested JSON Pointer group. The other two groups pass on master because merged
PR #235 changed schema-array traversal after the release tag. The remaining
failure is minimized in `research/reports/P0-09-json-schema-upstream-reverification-2026-12-03.md`.

A local-only patch in ignored upstream checkouts preserves the opaque URN base
for `#/…` references and adds a two-outcome regression. After it, all ten
focused groups pass on master; the release still has the two relative-URI
errors already fixed by later master. The complete upstream unit suites passed
before and after the patch. On the pinned Draft 7 corpus, master changed from
2 fastjsonschema execution errors to 0; release changed from 8 to 6. The strict
cross-validator report remains red because the Rust 0.33.0 lane still has one
mismatch. This experiment is not an upstream submission, a validator choice or
an incident disposition.

Rust `jsonschema` `rust-v0.64.1` and master were also tested with the DIFF-005
and DIFF-006 raw JSON literals, with `arbitrary-precision` both off and on.
Feature-on matches both expected results in both revisions. Feature-off still
rounds the DIFF-005 instance during `serde_json` parsing; DIFF-006 matches.
Commands, source/lock hashes, suite outcomes and limitations are in the
re-verification report and manifest. DIFF-001–009 remain open.

## Next implementation slices

1. Import official JSON Schema Test Suite at exact revision/license; run the same dialect subsets, compare validators and standalone parsing (duplicates, invalid Unicode, large numbers). Add deterministic proptest generators and shrinking; persist minimized raw input plus seed and schema ID. Do not use shared normalization that erases the property under test.
2. Compare docs extractors on identical frozen bytes, then independently compare against source anchors. Compare Clang and Rust C++ frontend only for facts each claims to resolve. Explicitly classify unsupported, unknown, errors, incomplete, accept/reject, differences in scope. Never equate Unknown with rejected or absent.
3. For inclusion/equivalence use independent witness validation; bounded enumeration is not a universal proof. Include direction-specific compatibility, transport and version skew. Roundtrip plus independent golden and mutation tests; verify output normalization itself against independently authored cases.
4. Incident record per disagreement: case hash, exact input, raw outputs, versions/build flags/lock hashes, expected rationale, shared lineage, minimal reproducer, reviewer, status, next step. Preserve the observed report; no automated baseline rewriting. For API behavior use authorized local/cloud checks under original spec. For generic validator defects static reproduction is sufficient; Telegram live behavior is irrelevant to JSON Schema engine equality.
5. Measure coverage per engine and domain, not number of passing tests alone. If all engines share a bug, independent spec-derived expectations/Lean predicates and negative tests should catch it. When no independent alternative exists, document missing independence and require review; do not fabricate one.

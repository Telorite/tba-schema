# Independent differential testing

The unit under test is an operation on a defined domain, not a library name. For every pair declare exact input bytes/dialect, scope, config, supported features, output relation, shared code and expected outcomes. D/O/C remain distinct source evidence; this is a second axis testing extraction/validation implementations on the same input. A mismatch is not source disagreement and requires its own incident. Never majority-vote or infer correctness from agreement. Tests complement Lean, not replace it.

## Runnable bootstrap spike

`fixtures/differential/draft7.json` stores raw schema and instance strings and independently authored expected booleans. Each lane parses the raw strings separately. The two Python lanes share CPython's JSON parser and Python numeric representation; they use independently implemented validators. Rust lane uses serde_json arbitrary_precision and jsonschema with default network/file features disabled. Corpus is fixed synthetic reviewed Draft 7 only, no refs or format assertions, no default insertion, no network/credentials. Do not feed untrusted arbitrary schemas to fastjsonschema (code generation). For general testing enforce OS sandbox and resource limits. Reference for expectations: https://json-schema.org/draft-07/json-schema-core (instance equality), https://json-schema.org/draft-07/json-schema-validation (const, enum, multipleOf, length, integer, oneOf). No claim that these are accepted Telegram facts.

This three-lane harness and its reports are retained for historical replay. By maintainer direction, Python `jsonschema` is excluded from the forward candidate set; new version checks in this follow-up target `fastjsonschema` and Rust `jsonschema`. Do not delete or reinterpret the old lane's measurements.

Provision explicitly then:

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
# Partial research run, never a successful full gate:
.venv/bin/python differential/run.py --python-only --report artifacts/python-diff.json
```

Exit 0 = full success, 1 = disagreement or golden mismatch, 3 = engine execution error, 4 = partial without mismatches. Missing dependencies/build failures fail before comparison. Reports retain per-engine booleans/errors, input digest and versions. Full gate fails if known mismatches reproduce. Do not mark the candidate audit green by omitting these rows. CI runs ordinary bootstrap checks separately from the intentionally strict research gate; a failing candidate gate blocks adoption in the affected domain. The committed historical result is `research/results/differential-synthetic.json`; the runner defaults to a new ignored file under `target/research/` and never overwrites that baseline. Rust binary hash is captured; exact Cargo graph is retained in `Cargo.lock`. Python package pins are not proof of artifact reproducibility.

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

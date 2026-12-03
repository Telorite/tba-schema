# DIFF-004 — multiple-decimal

Status: Detected / unresolved; candidate validator divergence, not an accepted Telegram fact. No upstream issue filed. Static validator behavior; no Telegram API experiment is relevant. Independent maintainer review remains pending.

## Reproducer (synthetic Draft 7)

Schema:
```json
{"$schema":"http://json-schema.org/draft-07/schema#","multipleOf":0.1}
```

Instance:
```json
0.3
```

Independent golden expectation: `true`. Rationale: Mathematical quotient equals integer 3. Normative basis: https://json-schema.org/draft-07/json-schema-core and https://json-schema.org/draft-07/json-schema-validation.

Occurrence fingerprint: SHA-256 of `schema_json + LF + instance_json` is `2b1eb3186b8a6be359adef5ad371896fa53000e1a252bcaa28e1524f95e83c8a`. The full raw-case corpus SHA-256 is `a67fc827eacaeb3b5b1656711f1e38c8a07f5aa6b92af382199ad498ba1941d0`.

Observed 2026-12-02 on Python 3.14.10, `jsonschema==4.26.0`, `fastjsonschema==2.21.2`, Rust `jsonschema==0.33.0`:

| Engine | Valid |
|---|---|
| jsonschema 4.26.0 | false |
| fastjsonschema 2.21.2 | true |
| Rust jsonschema 0.33.0 | true |

Python `jsonschema` 4.26.0 evaluates float division (`0.3 / 0.1 == 2.9999999999999996`) and rejects this case. The fastjsonschema float path uses `Decimal(repr(...))`; the Rust validator accepts it. This result is independent of DIFF-005: the official suite also finds a negative-number `multipleOf` case rejected by Rust.

Evidence: `research/results/differential-synthetic.json` (SHA-256 `9d8d78a20b7f2f65bef11ea94c10706d6c7c3c0df0a233ecc8c438217259a249`), `differential/observed-python.json`, and the preserved pre-index suite report `research/results/official-json-schema-draft7-report-before-local-resource-index.json` (SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`). Python lanes share CPython parsing/numeric semantics; the Rust lane uses serde_json and a separate validator. Reproduce the 22-case comparison with `PYTHON=.venv/bin/python ./scripts/differential.sh`; the strict research gate exits 1 on known mismatches. No engine is selected by voting. Disposition remains unresolved pending independent review and a maintainer decision.

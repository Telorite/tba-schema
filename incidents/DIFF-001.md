# DIFF-001 — literal-number

Status: Detected / unresolved; candidate validator divergence, not an accepted Telegram fact. No upstream issue filed. Static validator behavior; no Telegram API experiment is relevant. Independent maintainer review remains pending.

## Reproducer (synthetic Draft 7)

Schema:
```json
{"$schema":"http://json-schema.org/draft-07/schema#","type":"object","properties":{"p":{"const":true}}}
```

Instance:
```json
{"p":1}
```

Independent golden expectation: `false`. Rationale: Numeric one is not boolean true. Normative basis: https://json-schema.org/draft-07/json-schema-core and https://json-schema.org/draft-07/json-schema-validation.

Occurrence fingerprint: SHA-256 of `schema_json + LF + instance_json` is `5f20cfe43e97145ced733fac70dd61284b5ae9fd6793ff9bf428d20c67103d72`. The full raw-case corpus SHA-256 is `a67fc827eacaeb3b5b1656711f1e38c8a07f5aa6b92af382199ad498ba1941d0`.

Observed 2026-12-02 on Python 3.14.10, `jsonschema==4.26.0`, `fastjsonschema==2.21.2`, Rust `jsonschema==0.33.0`:

| Engine | Valid |
|---|---|
| jsonschema 4.26.0 | false |
| fastjsonschema 2.21.2 | true |
| Rust jsonschema 0.33.0 | false |

The fastjsonschema 2.21.2 generated validator compares the value directly with Python `!=` (`draft06.py`, `generate_const`); Python considers `True == 1`. The independent Python `jsonschema` and Rust lanes reject the numeric instance. The pinned JSON Schema Test Suite also retains related const/enum boolean-number counterexamples: 26 fastjsonschema mismatching test instances across `const.json` and `enum.json` (suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f`). Those are additional occurrences; see the full report artifact, not a basis for closing this incident.

## Version re-verification — 2026-12-03

With `fastjsonschema==2.22.3`, the exact synthetic occurrence now returns `false` in all three lanes, matching the golden expectation. Upstream changelog 2.22.0 records a fix for comparing `enum` and `const` values. The new official-suite run also has zero fastjsonschema mismatches overall, but retains execution errors in unrelated reference cases. This updated observation does not close DIFF-001; it remains unresolved pending independent review and maintainer disposition. New evidence: `research/results/incident-reverification-fastjsonschema-2.22.3.json` (SHA-256 `b7447b4f62a2cdb6a3d4bc4d78f848512e23b7366cbc568e104ebd98c622044f`) and `research/results/official-json-schema-draft7-fastjsonschema-2.22.3.json` (SHA-256 `86141948bd5292948b6ecda2d4bafad1198d60beb946af094955e557cb2ef535`).

Evidence: `research/results/differential-synthetic.json` (SHA-256 `9d8d78a20b7f2f65bef11ea94c10706d6c7c3c0df0a233ecc8c438217259a249`), `differential/observed-python.json`, and the preserved pre-index suite report `research/results/official-json-schema-draft7-report-before-local-resource-index.json` (SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`). Python lanes share CPython parsing/numeric semantics; the Rust lane uses serde_json and a separate validator. Reproduce the 22-case comparison with `PYTHON=.venv/bin/python ./scripts/differential.sh`; the strict research gate exits 1 on known mismatches. No engine is selected by voting. Disposition remains unresolved pending independent review and a maintainer decision.

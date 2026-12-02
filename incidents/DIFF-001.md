# DIFF-001 — literal-number

Status: Detected / unresolved; candidate validator divergence, not an accepted Telegram fact. No upstream issue filed. Independent review and Rust comparison pending. Static defect hypothesis only; no Telegram API experiment is relevant to generic JSON Schema validation.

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

Observed Python 3.13.5 results:

| Engine | Valid |
|---|---|
| jsonschema 4.26.0 | false |
| fastjsonschema 2.21.2 | true |
| Rust jsonschema 0.33.0 | Not run |

Evidence: `../differential/observed-python.json`, corpus SHA-256 `a67fc827eacaeb3b5b1656711f1e38c8a07f5aa6b92af382199ad498ba1941d0`. Shared CPython JSON parsing and numeric semantics are potential common-mode factors. Related cases may share root cause but are separate occurrences. Reproduce with `python differential/run.py --python-only --report artifacts/python-diff.json`; strict exit 1 is expected for the current corpus/versions. Next: isolate cause, compare Rust and official test suite, independently review normative expectation, pin graph and decide affected supported scope. Do not remove the case or silently select an engine.

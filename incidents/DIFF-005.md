# DIFF-005 — negative-min

Status: Detected / unresolved; candidate validator precision divergence, not an accepted Telegram fact. No upstream issue filed. Static validator behavior; no Telegram API experiment is relevant. Independent maintainer review remains pending.

## Reproducer (synthetic Draft 7)

Schema:
```json
{"$schema":"http://json-schema.org/draft-07/schema#","type":"integer","minimum":-9223372036854775808}
```

Instance:
```json
-9223372036854775809
```

Independent golden expectation: `false`. The integer is strictly below the inclusive minimum.

Occurrence fingerprint: SHA-256 of `schema_json + LF + instance_json` is `291e9ad3b9631cf29417dcecacf7110e4068dc4d31c031e03dd29d5baba55c50`. The full raw-case corpus SHA-256 is `a67fc827eacaeb3b5b1656711f1e38c8a07f5aa6b92af382199ad498ba1941d0`.

Observed 2026-12-02 on Python 3.14.10, `jsonschema==4.26.0`, `fastjsonschema==2.21.2`, Rust `jsonschema==0.33.0`:

| Engine | Valid |
|---|---|
| jsonschema 4.26.0 | false |
| fastjsonschema 2.21.2 | false |
| Rust jsonschema 0.33.0 | true |

The Rust lane uses `serde_json` with `arbitrary_precision`, but jsonschema 0.33.0's numeric comparison fallback converts a number that does not fit `u64`/`i64` to `f64` (`src/ext/numeric.rs`). The instance and bound round to the same binary64 value, so this boundary is accepted. This is evidence about the tested Rust candidate, not an accepted conclusion about any Telegram field range.

Evidence: `research/results/differential-synthetic.json` (SHA-256 `9d8d78a20b7f2f65bef11ea94c10706d6c7c3c0df0a233ecc8c438217259a249`), full input corpus SHA above, Rust `Cargo.lock` SHA-256 `e7261be1a2c1162c84876dfd768b1542a98f08c13b3a5c57127c8d319216a000`. Reproduce the full 22-case comparison with `PYTHON=.venv/bin/python ./scripts/differential.sh`; exit 1 is expected. No engine is selected by voting; retain this occurrence until independently reviewed and dispositioned.

## Rust upstream re-verification — 2026-12-03

The exact schema and instance JSON literals above were passed as strings to
`serde_json::from_str::<Value>` with no intermediate `f64`. Both
`jsonschema` `rust-v0.64.1` (`608a28be9c1caece320005387e659b1a9e55c096`) and
upstream master (`883785c3cb37ed5a8f6bf3240bab35096a900fb0`) return `false`,
matching the independent expected result, when `arbitrary-precision` is
enabled. With the feature disabled, both return `true`: `serde_json` itself
parses the out-of-range integer as the rounded binary64 value
`-9.223372036854776e+18`. This feature-off result is a parsing/representation
limitation in the tested configuration; it is not evidence that the raw
integer was rounded by the harness. Exact source, scratch-lock hashes, raw
probe protocol and limitations are in
`research/reports/P0-09-json-schema-upstream-reverification-2026-12-03.md`.
DIFF-005 remains open pending independent review and maintainer disposition.

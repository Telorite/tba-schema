# DIFF-006 — negative-multipleOf

Status: Detected / unresolved; Rust candidate validator mismatch on the pinned official JSON Schema Test Suite. No upstream issue filed. Static validator behavior; no Telegram API experiment is relevant. Independent maintainer review remains pending.

## Reproducer

Suite: `validation/tests/multipleOf.json`, group `multipleOf number`.

Schema:
```json
{"multipleOf":1.5}
```

Instance: `-4.5`

Expected: `true`, because `-4.5 / 1.5 = -3`.

Observed with suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f`, Python `jsonschema==4.26.0`, `fastjsonschema==2.21.2`, Rust `jsonschema==0.33.0`:

| Engine | Valid |
|---|---|
| jsonschema 4.26.0 | true |
| fastjsonschema 2.21.2 | true |
| Rust jsonschema 0.33.0 | false |

The tested Rust crate's `src/ext/numeric.rs::is_multiple_of_float` returns false when `value < multiple` before evaluating the quotient. A negative instance is therefore rejected for this positive non-integer divisor. This is a local source-based explanation of the observed result, not a vendor fix or a closure decision.

Evidence: official case file SHA-256 `15d92524119862e71de42533a55b6d574216f1ce859ad64dd897ae825abe850d`; pre-index retained cross-engine report `research/results/official-json-schema-draft7-report-before-local-resource-index.json`, SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`; Rust dependency lock SHA-256 `e7261be1a2c1162c84876dfd768b1542a98f08c13b3a5c57127c8d319216a000`. Reproduce with the pinned suite runner described in `docs/p0-report.ru.md`. Disposition remains unresolved; do not infer a winner from the two agreeing lanes.

## Rust upstream re-verification — 2026-12-03

Using the original raw numeric literals (`{"multipleOf":1.5}` and `-4.5`),
parsed directly from strings, both `jsonschema` `rust-v0.64.1`
(`608a28be9c1caece320005387e659b1a9e55c096`) and upstream master
(`883785c3cb37ed5a8f6bf3240bab35096a900fb0`) return `true` with
`arbitrary-precision` both disabled and enabled. Thus this recorded mismatch
does not reproduce on these newer revisions/configurations; the prior 0.33.0
observation remains historical evidence and the incident remains open.
Commands, scratch lock hashes and scope limits are in
`research/reports/P0-09-json-schema-upstream-reverification-2026-12-03.md`.

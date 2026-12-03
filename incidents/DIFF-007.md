# DIFF-007 — const-nul-codegen

Status: Detected / unresolved; fastjsonschema execution error on a pinned official-suite group. No upstream issue filed. Static validator behavior; no Telegram API experiment is relevant. Independent maintainer review remains pending.

## Reproducer

Suite: `validation/tests/const.json`, group `nul characters in strings`.

Schema:
```json
{"const":"hello\u0000there"}
```

The group's two expected outcomes are `true` for the identical string and `false` for `"hellothere"`.

Observed with suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f`, Python `jsonschema==4.26.0`, `fastjsonschema==2.21.2`, Rust `jsonschema==0.33.0`:

| Engine | Outcome |
|---|---|
| jsonschema 4.26.0 | Both expected outcomes |
| fastjsonschema 2.21.2 | `SyntaxError: source code string cannot contain null bytes` while compiling; neither test ran |
| Rust jsonschema 0.33.0 | Both expected outcomes |

This is an execution error, not an acceptance/rejection result. The official suite runner retains the entire failed group.

Evidence: official case file SHA-256 `101260a1a2adfbe7e334ec634a49235ddf8345040ea5a715a8a99127aff3cccd`; pre-index retained cross-engine report `research/results/official-json-schema-draft7-report-before-local-resource-index.json`, SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`; suite commit `e2a68a15cd490750fd6b95e604e4054d7d978d1f`. Reproduce with the pinned suite runner described in `docs/p0-report.ru.md`. Disposition remains unresolved.

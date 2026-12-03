# DIFF-008 — fastjsonschema-reference-resolution

Status: Detected / unresolved; fastjsonschema 2.21.2 failed to compile ten pinned official-suite reference groups; 2.22.3 still fails three of the ten focused groups. No upstream issue filed. These are execution errors, not reclassified as invalid instances. Independent maintainer review remains pending.

## Reproducer and scope

Suite commit: `e2a68a15cd490750fd6b95e604e4054d7d978d1f`. Engine: `fastjsonschema==2.21.2`. The suite runner supplies only captured `externalSchemas` and has no network resolver.

| Suite file | Group | Error | Test instances |
|---|---|---|---:|
| `anchor-legacy.json` | `Location-independent identifier` | `Unresolvable ref: foo` | 2 |
| `anchor-legacy.json` | `Location-independent identifier with base URI change in subschema` | `Unresolvable ref: foo` | 2 |
| `anchor-legacy.json` | `Reference an anchor with a non-relative URI` | `Unresolvable ref: foo` | 2 |
| `anchor-legacy.json` | `URN base URI with URN and anchor ref` | `Unresolvable ref: something` | 2 |
| `anchor-legacy.json` | `anchor within remote ref` | `Unresolvable ref: foo` | 2 |
| `anchor-legacy.json` | `Location-independent identifier in remote ref` | `Unresolvable ref: foo` | 2 |
| `anchor-legacy.json` | `$ref to $ref finds detached $anchor` | `Unresolvable ref: detached` | 2 |
| `id-legacy.json` | `refs with relative uris and defs` | `Unresolvable ref: definitions` | 3 |
| `id-legacy.json` | `relative refs with absolute uris and defs` | `Unresolvable ref: definitions` | 3 |
| `id-legacy.json` | `URN ref with nested pointer ref` | `Unresolvable ref: bar` | 2 |

The other two lanes returned results for these 22 test instances. The Rust and Python results match the official expected outcomes. In the 2.21.2 run, fastjsonschema outcomes remained unknown because compilation failed.

## Version re-verification — 2026-12-03

With `fastjsonschema==2.22.3`, seven groups in the focused set return the expected outcomes. Three still fail at compile time with `JsonSchemaDefinitionException: Unresolvable ref`: `refs with relative uris and defs`, `relative refs with absolute uris and defs`, and `URN ref with nested pointer ref`. The broader official suite records 8 errored instances across these three groups. No error is treated as rejection. DIFF-008 remains open pending independent review and maintainer disposition; see `research/results/incident-reverification-fastjsonschema-2.22.3.json` (SHA-256 `b7447b4f62a2cdb6a3d4bc4d78f848512e23b7366cbc568e104ebd98c622044f`).

Evidence: `anchor-legacy.json` SHA-256 `f8ad8343f3ae84865b57339551e369305318109fef35ee404f04a90fa7676adc`; `id-legacy.json` SHA-256 `68a11c1d27bdce54d2168622ead355e7958ec8705716cdd4fc375c6a5f0a5021`; pre-index retained report `research/results/official-json-schema-draft7-report-before-local-resource-index.json`, SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`. Reproduce with the pinned suite runner described in `docs/p0-report.ru.md`. Do not count these errors as either valid or invalid.

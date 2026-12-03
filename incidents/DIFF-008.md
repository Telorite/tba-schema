# DIFF-008 — fastjsonschema-reference-resolution

Status: Detected / unresolved. Release `v2.22.3` still fails three of ten pinned official-suite reference groups; upstream master before a local patch fails one. These are execution errors, not invalid instances. An ignored-worktree patch fixes the remaining master occurrence, but is not an upstream submission, incident disposition or validator selection. Independent maintainer review remains pending.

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

With release `fastjsonschema==2.22.3`, seven groups in the focused set return the expected outcomes. Three still fail at compile time with `JsonSchemaDefinitionException: Unresolvable ref`: `refs with relative uris and defs`, `relative refs with absolute uris and defs`, and `URN ref with nested pointer ref`. The broader official suite records 8 errored instances across these three groups. No error is treated as rejection. DIFF-008 remains open pending independent review and maintainer disposition; see `research/results/incident-reverification-fastjsonschema-2.22.3.json` (SHA-256 `b7447b4f62a2cdb6a3d4bc4d78f848512e23b7366cbc568e104ebd98c622044f`).

## Upstream source re-verification — 2026-12-03

Exact source pins: release tag `v2.22.3` at `9d3f5ee74d0749ef4abf695f370437aca5f9d56c`; master at `5902aeb846aaac02f161425ed08ecfd55e5dc226`. Before local changes, release failed 3/10 focused groups; master failed only `URN ref with nested pointer ref`. The two relative-URI groups pass on master after merged PR #235 (`deff36e64afc10ad41c16f086acad88f3869251b`), which added traversal into schema arrays after the release tag. Seven URI/anchor controls passed on both source revisions.

The remaining case is minimized to an embedded schema with `$id: "urn:uuid:…"`, an outer `$ref` to that URN and nested `$ref: "#/definitions/bar"`. Expected results are `"bar" => true` and `12 => false`; baseline compilation fails with `Unresolvable ref: bar`. The runner parses the pinned suite case, registers only suite-provided resources, blocks network fallback and independently reproduces the failure with the minimized shape. `urllib.parse.urljoin(URN, "#/definitions/bar")` drops the base URI, yielding only the fragment.

A local-only patch was tested in both ignored upstream worktrees: preserve the base URI for fragment-only JSON Pointer references beginning `#/`, and add `test_urn_base_uri_with_nested_pointer_ref`. A broader first attempt for every `#…` fragment broke the named URN-anchor control; it was narrowed and all seven controls passed again. After the narrow patch, master passes all 10 focused groups; release still fails the two relative-URI groups addressed after its tag by PR #235.

On the pinned 285-group / 972-instance Draft 7 corpus, master changed from 2 fastjsonschema execution errors to 0; release changed from 8 to 6. The release's remaining six errors are the two relative-URI groups. Full upstream suites passed before and after the local patch. The cross-validator gate remains red because Rust `jsonschema` 0.33.0 retains one mismatch. Commands, test counts, output hashes, issue/PR search and limitations are recorded in `research/reports/P0-09-json-schema-upstream-reverification-2026-12-03.md` and `research/manifests/json-schema-draft7.toml`.

Evidence: `anchor-legacy.json` SHA-256 `f8ad8343f3ae84865b57339551e369305318109fef35ee404f04a90fa7676adc`; `id-legacy.json` SHA-256 `68a11c1d27bdce54d2168622ead355e7958ec8705716cdd4fc375c6a5f0a5021`; pre-index retained report `research/results/official-json-schema-draft7-report-before-local-resource-index.json`, SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`. Reproduce with the pinned suite runner described in `docs/p0-report.ru.md`. Do not count these errors as either valid or invalid.

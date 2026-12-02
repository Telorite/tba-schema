# DIFF-009 — offline-external-reference

Status: Re-tested; the original harness block was removed by registering a suite-provided nested `$id` resource locally. The candidate returned the two expected outcomes on this occurrence. The incident remains open pending independent review and maintainer disposition; no network request was made and no upstream issue was filed.

## Reproducer and scope

Suite commit: `e2a68a15cd490750fd6b95e604e4054d7d978d1f`; suite file `validation/tests/id-legacy.json`; group `remote HTTP ref with nested absolute ref`; two test instances.

The first fastjsonschema run returned `RuntimeError: blocked unregistered external reference: http://localhost:1234/the-nested-id.json`. The suite case does contain this resource as a nested schema with that absolute `$id`, inside its locally supplied `externalSchemas` entry; the original harness registered only top-level entries. The network denial was correct, but the local resource index was incomplete.

The research harness was updated (ignored `target/research/run_official_json_schema_suite.py`) to index absolute `$id` resources recursively within the suite-provided schemas for the fastjsonschema handler. It does not modify the validator, test inputs, expected values, Python `jsonschema` or Rust lane. Unknown URIs still raise an error. The focused replay ran inside a network namespace with no network and returned `[false, true]`, matching the suite's expected values. The full offline suite rerun also executed both fastjsonschema instances for this case and retained no DIFF-009 error row.

The original blocked result is preserved in the pre-change report
`target/research/official-json-schema-draft7-report-before-local-resource-index.json`
(SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`).
The updated full report has SHA-256
`6820101b5f27bc0ba947bf8ebe6df4ab0effde3cfbf9d8397e70570d325b8f36`;
the full rerun log is
`target/research/official-suite-local-id-index-rerun.log` (SHA-256
`68d928317e6bf31145f724ddf8674c67ce378267a65226eb1aa9c5933fabdaef`).
The focused replay script is
`target/research/replay_DIFF-009-local-resource.py` (SHA-256
`09454af02d7f681c4aae0cd3b412b265f3fae466b3f6418a6fdea9ac231c6cdc`)
and its output log SHA-256 is
`5c5dc5471c7c86191fb6a2b2dfa71c5b4d8635053cb4da8a352f65d280596a30`.

Evidence: `id-legacy.json` SHA-256 `68a11c1d27bdce54d2168622ead355e7958ec8705716cdd4fc375c6a5f0a5021`; original pre-index report SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`; updated full report SHA-256 `6820101b5f27bc0ba947bf8ebe6df4ab0effde3cfbf9d8397e70570d325b8f36`; updated runner SHA-256 `3b9e0e0d0c0626ecbf82959a3ed01274783e52c72d5cef2368b723c9063d2b82`. The no-network full-suite rerun exited 1 because other known errors and mismatches remain; this case itself matched both expected values. No engine result is inferred for the still-failing groups. Disposition for this occurrence: technically re-tested, pending independent review and maintainer authorization.

# DIFF-009 — offline-external-reference

Status: Re-tested; the original harness block was removed by registering a suite-provided nested `$id` resource locally. The candidate returned the two expected outcomes on this occurrence. The incident remains open pending independent review and maintainer disposition; no network request was made and no upstream issue was filed.

## Reproducer and scope

Suite commit: `e2a68a15cd490750fd6b95e604e4054d7d978d1f`; suite file `validation/tests/id-legacy.json`; group `remote HTTP ref with nested absolute ref`; two test instances.

The first fastjsonschema run returned `RuntimeError: blocked unregistered external reference: http://localhost:1234/the-nested-id.json`. The suite case does contain this resource as a nested schema with that absolute `$id`, inside its locally supplied `externalSchemas` entry; the original harness registered only top-level entries. The network denial was correct, but the local resource index was incomplete.

The tracked harness `research/p0/json-schema/run_official_suite.py` indexes absolute `$id` resources recursively within the suite-provided schemas for the fastjsonschema handler. It does not modify the validator, test inputs, expected values, Python `jsonschema` or Rust lane. Unknown URIs raise an error. The tracked focused replay harness `research/p0/json-schema/replay_diff009.py` returned `[false, true]` for all three lanes, matching the suite's expected values; the rerun was offline and did not make a network request. The full suite rerun also executed both fastjsonschema instances for this case and retained no DIFF-009 error row.

The original blocked result is preserved in the pre-change report
`research/results/official-json-schema-draft7-report-before-local-resource-index.json`
(SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`).
The updated full report is tracked at
`research/results/official-json-schema-draft7-report.json`, SHA-256
`6820101b5f27bc0ba947bf8ebe6df4ab0effde3cfbf9d8397e70570d325b8f36`.
The focused all-lane replay is
`research/results/DIFF-009-local-replay.json`, SHA-256
`c36f47c9a22f3e048c1088a626f8e6cba1b75ccb569247a59635f4836ac0ba89`.

Evidence: `id-legacy.json` SHA-256 `68a11c1d27bdce54d2168622ead355e7958ec8705716cdd4fc375c6a5f0a5021`; original pre-index report SHA-256 `7dd86ba8b76b450040abc25ca39459516b3ec40c731e794094788eece017daff`; updated full report SHA-256 `6820101b5f27bc0ba947bf8ebe6df4ab0effde3cfbf9d8397e70570d325b8f36`; focused incident re-verification SHA-256 `adbeaf76d2a5d9188b1cb74891cfeadb393d1cac417312bc1726f471751952ef`. The no-network full-suite rerun exited 1 because other known errors and mismatches remain; this case itself matched both expected values in all lanes. No engine result is inferred for the still-failing groups. Disposition for this occurrence: technically re-tested, pending independent review and maintainer authorization.

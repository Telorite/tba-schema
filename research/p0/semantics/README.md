# P0-11 documentation specimen evidence records

This directory contains research-only tooling for the five documentation
specimens named in `docs/p0.md`: `getUpdates`, `User`, `getMe`, `sendMessage`
and `LivePhoto`.

`specimens.json` is a manually authored golden fixture for one exact captured
HTML page. It records field names, short type tokens, requiredness, selected
constraints and source line numbers. It does not contain documentation
descriptions and is not a Telegram contract.

`extract_evidence.py` verifies the pinned HTML and parser-output hashes, checks
the fixture's source anchors, and emits deterministic provisional evidence
records with `present`, `unknown`, `unsupported` and `error` states. It reuses
the already-generated `tba-parser` and GramIO projections; it does not parse
the page into a schema, contact Telegram, or modify Teloxide.

Representation is fixed by maintainer decisions B012/B013 in
[`../../../docs/decisions.md`](../../../docs/decisions.md): literal `True` is
optional `boolean` + `const: true` (never a default), and requiredness comes
only from the Required column while prose-only conditions remain `unsupported`.
These are evidence-format policies, not an accepted Telegram contract.

The report is
[`../../reports/P0-11-provisional-evidence-records.md`](../../reports/P0-11-provisional-evidence-records.md).
The permitted result is
[`../../results/provisional-evidence-specimens-2026-12-03.json`](../../results/provisional-evidence-specimens-2026-12-03.json).
Exact input/output hashes and limitations are in
[`../../manifests/p0-docs-extraction-2026-12-03.toml`](../../manifests/p0-docs-extraction-2026-12-03.toml).

```sh
python3 research/p0/semantics/extract_evidence.py \
  --html target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body \
  --tba target/research/p0-docs-extraction/tba-parser-final-check2-output.json \
  --gramio target/research/p0-docs-extraction/gramio-tracked-harness-output.json \
  --output research/results/provisional-evidence-specimens-2026-12-03.json

python3 -m unittest discover -s research/p0/semantics -p 'test_*.py' -v
```

`review_specimens.mjs` separately re-parses the captured HTML with cheerio and
checks the fixture's headings, field order, source lines, declared types,
requiredness and recorded facets without using either schema projection. cheerio
shares the parse5/htmlparser2 lineage with the GramIO harness, so this is not an
independent parser implementation. It requires the ignored GramIO checkout's
`node_modules`:

```sh
node research/p0/semantics/review_specimens.mjs \
  --html target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body \
  --fixture research/p0/semantics/specimens.json \
  --cheerio target/research/p0-docs-extraction/gramio-schema-parser/node_modules/cheerio \
  --output research/results/specimen-self-review-2026-12-03.json
```

The author self-review found 0 mismatches in the recorded scope. It is not a
second-person review, and it identified unrecorded prose/unit/transport facets
that remain outside the fixture. The captured HTML, full parser projections and
cheerio installation remain ignored under `target/research/`; a clean checkout
cannot replay either run. The fixture and result remain provisional and do not
select a parser, accept Telegram semantics, or authorize P1.

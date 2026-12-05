# P0-04 documentation parser comparison

This is a research-only comparison of existing parsers on one captured Bot API
HTML input. It is not a production adapter, an accepted Telegram contract, or
a dependency selection.

The detailed findings are in
[`../../reports/P0-04-docs-parser-diff.md`](../../reports/P0-04-docs-parser-diff.md).
Source revisions, input/output hashes and dependency limitations are in
[`../../manifests/p0-docs-extraction-2026-12-03.toml`](../../manifests/p0-docs-extraction-2026-12-03.toml).
The compact permitted result is
[`../../results/docs-parser-differential.json`](../../results/docs-parser-differential.json).
The independently reviewed comparator output, retaining full nested annotation
paths while preserving the original result, is
[`../../results/docs-parser-differential-comparator-review-2026-12-03.json`](../../results/docs-parser-differential-comparator-review-2026-12-03.json).

## Comparator

`compare_outputs.py` consumes two already-generated local JSON projections. It
does not parse HTML, normalize descriptions into semantic claims, or modify
either parser. Type shape, annotations (`default`, `const`, enum/range/length),
requiredness, multipart classification, object unions/shapes, version metadata,
description text, record link fragments and GramIO-specific markers are reported separately.
Reference resolution and GramIO reference-to-target anchors are also checked.
It pins the projection SHA-256 values by default; `--allow-different-hashes`
is an explicit research override.
The `--compact` output omits raw prose and raw annotation values while retaining
discrepancy paths, counts, structural type shapes and annotation-role
classifications.

Nineteen synthetic unit tests exercise the normalizer and comparator
independently, including JSON bool/number equality, explicit null/empty enum
presence, duplicate-name rejection, and nested annotation-path retention:

```sh
python3 -m unittest discover -s research/p0/docs -p 'test_*.py' -v
```

The tracked first-party runners are `tba-parser-projection.patch`,
`ark_local_html.rs`, and `gramio_local_html.mjs`. They read the supplied local
HTML file and serialize each parser's output; none calls Telegram. The
tba-parser patch changes only its isolated binary runner/workspace boundary,
exposes the existing `MethodArgs::WithMultipart` classification, and removes
the runner's unused direct `reqwest` dependency; pinned parser modules are
untouched. After applying the patch, regenerate the ignored lock offline before
the `--locked` replay. The reduced graph is not yet fully license-audited and
does not imply parser adoption.
`ark-harness-dependency.patch` adds the exact serde_json dev dependency needed
by the local projection example. Apply patches only to isolated research copies,
not an upstream checkout.

## Replay boundary

The captured HTML, parser checkouts, complete generated outputs, npm dependency
tree and build products remain external/ignored under `target/research/`. The
HTML is intentionally not redistributed. The exact commands, source pins and
limitations are in the P0-04 report and manifest. A replay therefore requires
the same external capture and locally provisioned pinned checkouts.

The GramIO local runner was executed in a network-isolated namespace and omitted
the optional `currencies.json` input. Its seven `Currencies` references are
reported as unresolved due to this input omission, not silently treated as
resolved or as parser failures. The npm lock hash was recorded locally but is
not tracked, and wheel/registry artifact hashes are unavailable; clean-checkout
dependency installation is not fully reproducible.

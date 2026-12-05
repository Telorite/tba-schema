# P0-12 external SDK witness comparison

This directory contains research-only verification tooling for the four-SDK
witness comparison recorded as P0-12. The compared SDKs are aiogram 3.34.0,
python-telegram-bot 22.8, grammY 1.48.0 with `@grammyjs/types` 5.2.0, and
telegraf 4.16.3 with `@telegraf/types` 7.1.0. All four are compared against the
same five-specimen fixture used by P0-11 (`getUpdates`, `User`, `getMe`,
`sendMessage`, `LivePhoto`).

The comparison is a manual reading of pinned declarations, not execution of the
SDKs. SDK agreement is witness evidence, not Telegram correctness; the SDKs are
downstream of the same documentation and the two TypeScript type packages share
attribution. No parser or Telegram contract is selected.

`verify_anchors.py` checks the tracked canonical result against the ignored
inputs:

```sh
python3 research/p0/sdk-witnesses/verify_anchors.py --strict
python3 -m unittest discover -s research/p0/sdk-witnesses -p 'test_*.py' -v
```

The verifier has two separate layers. The tracked-matrix layer works in a clean
checkout: it binds the docs cells to the P0-11 fixture, checks the 36-field and
3-return matrices and recomputes the aggregate counts. The external-byte layer
runs only when the ignored captures and extracted SDK trees are available: it
recomputes the documentation, archive and cited-file SHA-256 values, checks all
recorded line anchors, and conservatively checks requiredness markers in the
recorded declaration lines. The three docs return types and lines are bound to
the P0-11 fixture. SDK return-class labels are explicitly marked
`manual_review`; the verifier checks their counts and source type anchors, but
does not prove the semantic class. Requiredness remains a manual reading; the
marker check is not a Python or TypeScript parser.

The strict run requires the ignored inputs under `target/research/`. Without
`--strict`, a clean checkout checks the tracked matrix, reports missing ignored
inputs as warnings and exits 0; the unit tests exercise that clean-checkout path
requiredness-substitution and return-type-substitution negative cases, explicit
manual classification labels, and the declaration-marker helper for both
Python and TypeScript forms.

To rebuild the ignored inputs, download the pinned archives (or the pinned
`@telegraf/types` npm tarball), verify their SHA-256 values against
[`../../manifests/p0-sdk-witnesses-2026-12-04.toml`](../../manifests/p0-sdk-witnesses-2026-12-04.toml),
and extract them under `target/research/sdk-witnesses/` using the directory
names recorded in the result's `extracted_dir` fields. The exact tags,
revisions, release dates, archive hashes, cited-file hashes and license claims
are in that manifest. The result records only pins, hashes, short type tokens
and line anchors; it copies no SDK source and no documentation prose.

The canonical result is
[`../../results/sdk-witness-comparison-2026-12-04.json`](../../results/sdk-witness-comparison-2026-12-04.json).
The report is
[`../../reports/P0-12-provisional-sdk-witnesses.md`](../../reports/P0-12-provisional-sdk-witnesses.md).

Raw SDK archives, extracted trees and documentation captures remain ignored
under `target/research/`; redistribution rights for the documentation and for
the SDK sources are not established by this repository. The PTB license is
ambiguous in the archive: package metadata declares `LGPL-3.0-only`, the
repository `LICENSE` contains GPLv3 text, and `LICENSE.dual` permits GPLv3 or
LGPLv3. That ambiguity is recorded for reuse review, not resolved here.

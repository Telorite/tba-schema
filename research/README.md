# P0 research artifacts

This directory contains first-party research harnesses, pinned manifests and
small output artifacts needed to understand or replay the P0 checks. It is not
an accepted Telegram contract or a production dependency decision.

## JSON Schema Draft 7

Before running the Cargo commands in this section, provide an ignored scratch
directory for temporary files:

```sh
mkdir -p target/tmp
export TMPDIR="$PWD/target/tmp"
```

The retained suite reports contain test descriptions and expected/observed
booleans, not the suite's raw schemas or instances. The upstream MIT notice is
preserved in `licenses/JSON-Schema-Test-Suite-MIT.txt`. To rerun, provide a
separate clean checkout of the exact suite commit in
`manifests/json-schema-draft7.toml`. The suite is an external test dependency,
not vendored here. After an explicitly authorized checkout/provisioning step:

```sh
git clone https://github.com/json-schema-org/JSON-Schema-Test-Suite \
  target/research/JSON-Schema-Test-Suite
git -C target/research/JSON-Schema-Test-Suite checkout --detach \
  e2a68a15cd490750fd6b95e604e4054d7d978d1f

# Provision dependencies separately before offline test execution.
cargo fetch --locked
cargo fetch --manifest-path research/p0/hash-spike/Cargo.toml --locked
python3 -m venv .venv
.venv/bin/python -m pip install -r differential/requirements.txt

cargo build --locked --offline --example schema_oracle
cargo build --locked --offline --example _p0_official_suite_oracle
PYTHON=.venv/bin/python research/p0/json-schema/run_official_suite.py \
  --suite-root target/research/JSON-Schema-Test-Suite \
  --rust-bin target/debug/examples/_p0_official_suite_oracle \
  --report target/research/official-json-schema-draft7-rerun.json

PYTHON=.venv/bin/python research/p0/json-schema/reverify_incidents.py \
  --suite-root target/research/JSON-Schema-Test-Suite \
  --rust-bin target/debug/examples/_p0_official_suite_oracle \
  --synthetic-rust-bin target/debug/examples/schema_oracle \
  --report target/research/incident-reverification.json
```

The runners verify the exact suite commit and require a clean checkout; each
writes to a caller-selected report path and does not update retained baselines.
`replay_diff009.py` replays that single case from the suite checkout with network access disabled by its local
resource handlers. The focused report `results/incident-reverification.json`
records all DIFF-001–009 observations without changing incident status; its
`documented_observation_reproduced` fields are checks of prior observations,
not correctness verdicts. The strict full-suite research runner exits 1 on
known mismatches by design.

`reports/P0-09-json-schema-upstream-reverification-2026-12-03.md` records the
release/master source checks. Its patched upstream checkouts, full-suite logs,
Draft 7 replay JSON, Rust raw-literal probe and generated scratch locks remain
ignored under `target/research/upstream/`; the report and manifest retain their
pins, outcomes and hashes. The local patch is not an upstream submission, and
those ignored worktrees are required to replay the patch-specific results.

`p0/semantics/` contains the five-specimen evidence-record spike for
`getUpdates`, `User`, `getMe`, `sendMessage` and `LivePhoto`. Its manual golden
fixture and harness retain only names, short type tokens, requiredness, selected
constraints and source line anchors; descriptions are not copied. Representation
decisions B012/B013 in `docs/decisions.md` fix literal `True` as optional
`boolean` + `const: true` (no default) and keep prose-only conditions
`unsupported`. An author self-review re-parsed the HTML separately and found
0 mismatches in the recorded scope; second-person review and decisions about
unrecorded prose/unit/transport facets remain. It is research evidence, not P1
or a parser selection; the report is
`reports/P0-11-provisional-evidence-records.md`.

`p0/sdk-witnesses/` records the P0-12 comparison of the same five specimens
against aiogram 3.34.0, python-telegram-bot 22.8, grammY 1.48.0 with
`@grammyjs/types` 5.2.0, and telegraf 4.16.3 with `@telegraf/types` 7.1.0. The
canonical result is `results/sdk-witness-comparison-2026-12-04.json`; the
report is `reports/P0-12-provisional-sdk-witnesses.md`. Across 144 SDK-field
pairs, 129 are present and 15 absent, and every absence plus the two
`sendMessage.chat_id` requiredness differences is explained by the SDK's
declared Bot API version. The remaining differences are representation,
prose-only, unit or validation classes; they do not accept a contract or select
a parser. The verifier separates a tracked-matrix layer (binds docs cells to
the P0-11 fixture and recomputes aggregates) from an external-byte layer
(hashes and line anchors, available only with ignored inputs). Verify with:

```sh
python3 research/p0/sdk-witnesses/verify_anchors.py --strict
python3 -m unittest discover -s research/p0/sdk-witnesses -p 'test_*.py' -v
```

The strict run needs the ignored SDK archives/extractions and documentation
capture under `target/research/`; without `--strict`, a clean checkout checks
the tracked matrix and reports missing ignored inputs as warnings. The tests
bind docs returns to the P0-11 fixture and mark SDK return classifications as
manual. They cover clean-checkout warnings, field/return substitution and
declaration markers. Requiredness remains a manual reading; the declaration
marker check is a conservative consistency guard, not a language parser. Raw
archives and extracted trees are not redistributed, and the PTB license
ambiguity is recorded for reuse review.

The Python package versions are listed in `differential/requirements.txt`;
wheel hashes/platform-specific artifacts were not captured. The external test
suite checkout is not vendored. Full dependency provisioning and an
independently authored reviewer replay remain separate tasks. A clean checkout
therefore has tracked test inputs and harnesses, but exact environment replay
still depends on external toolchain/package artifacts and a separately pinned
suite checkout.

## SHA-256 comparison

`p0/hash-spike/` is a standalone, lock-pinned RustCrypto harness. Generate its
small synthetic byte corpus under ignored `target/` and compare it with the
system OpenSSL executable:

```sh
mkdir -p target/tmp
export TMPDIR="$PWD/target/tmp"
python3 research/p0/hash-spike/generate_corpus.py
python3 research/p0/hash-spike/recheck.py
```

The retained result is `results/hash-synthetic-recheck.json`. Historical output
and limitations are recorded in `reports/P0-10-hash-report.md`; the original
Telegram document captures are not included, so the historical 8-stream
comparison cannot be fully repeated.

## Cargo lock audit

The root `Cargo.lock` was resolved from the actual manifest and checked using
Rust 1.85.1 with `--locked --offline`. The research-only Cargo license check is
reproducible with:

```sh
mkdir -p target/tmp
export TMPDIR="$PWD/target/tmp"
cargo +stable deny --manifest-path Cargo.toml \
  --config research/manifests/cargo-deny-license-audit.toml \
  --offline --locked check licenses
```

This allowlist applies only to the bootstrap graph and is not a production or
distribution approval.

## Documentation parser differential

The P0-04 same-input parser comparison, exact run status, field-level
discrepancies, description and link-fragment comparisons, version metadata and
replay limits are recorded in
[`reports/P0-04-docs-parser-diff.md`](reports/P0-04-docs-parser-diff.md),
[`manifests/p0-docs-extraction-2026-12-03.toml`](manifests/p0-docs-extraction-2026-12-03.toml),
and [`results/docs-parser-differential.json`](results/docs-parser-differential.json).
`p0/docs/compare_outputs.py` checks only pre-generated projections and does not
parse HTML. Its synthetic normalizer/comparator tests run with:

```sh
python3 -m unittest discover -s research/p0/docs -p 'test_*.py' -v
```

Replaying the parser implementations requires the non-tracked raw capture,
pinned external source checkouts and provisioned dependency caches. The
captured HTML is not redistributed, the GramIO npm dependency artifacts are not
fully hash-pinned, and no parser is selected for production.

## Retention boundary

Raw Telegram documentation, crawled pages, third-party source checkouts,
large AST dumps, parser output schemas, build directories, and local logs remain
outside Git under ignored `target/research/`. Their allowed summary facts and
content hashes are recorded in the P0 report/manifests. Do not copy raw
documentation into this directory until redistribution rights are resolved.

The C++ harnesses and scoped summary report are tracked, but replay needs the
pinned external source trees, generated build inputs and AST/index outputs.
Documentation extraction still depends on external parser checkouts and a raw
HTML capture that is intentionally not vendored. Their limits remain explicit
in `docs/p0-report.ru.md`; this directory does not claim that every P0
experiment can yet be replayed from a clean checkout alone.

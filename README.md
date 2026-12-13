# TBA Schema

Independent Rust tooling for extracting, comparing and validating Telegram Bot API contracts, with a Lean specification and source-linked verification planned.

**Status: 0.1.1, reuse-first bootstrap / P0 research recorded; maintainer review pending.** Current public docs report Bot API 10.5, but this is not an accepted contract or a claim about cloud deployments. Official OpenAPI remains unconfirmed. P1 is blocked pending P0-07 review.

On this branch (PR #2 in `Telorite/tba-schema`, `feat/cpp-provider`, not yet merged): a C++ extractor producing observed IR from pinned TDLib sources (Clang AST dumps), offline Draft 7 differential gates (synthetic corpus plus a vendored pinned official suite) green in CI, an experimental IR-driven codegen (`tba-codegen`) generating a compiling Teloxide-flavoured SDK crate with measured structural/wire parity against teloxide-fork, and Lean abstract models (decimal normalization and coverage counters) under a two-tier axiom audit. None of this is an accepted contract, a production backend, or a refinement proof.

[Русский README](README.ru.md) · [P0 report (RU)](docs/p0-report.ru.md) · [Project specification (RU, original)](spec/project-v0.1.ru.md) · [Agent policy](AGENTS.md) · [P0 tasks](docs/p0.md)

## Design

```
D: docs       O: OpenAPI       C: C++ / TDLib
      \          |           /
        normalized evidence (not truth)
                      |
               semantic diff <--- SDK evidence
                      |
             individual incidents
                      |
         hypotheses -> tests -> independent review
                      |
         maintainer-approved accepted Lean contract
                      |
                exporters / SDK lowering
```

Cloud and local conformance observations are independent evidence. No majority vote, unconditional source precedence, automatic conflict resolution or inference of absence from missing extraction. See the original spec for the complete model and gates.

## Quick start

With Rustup and Elan installed, provision toolchains explicitly (network is required only for provisioning):

```sh
rustup toolchain install 1.85.1 --profile minimal --component rustfmt --component clippy
(cd verification && elan toolchain install leanprover/lean4:v4.19.0)
```

Then, from the repository root:

```sh
./scripts/provision.sh
cargo run --offline --locked -- --help
cargo run --offline --locked -- status
./scripts/check.sh
```

The root CLI exposes help, version and bootstrap status, plus `tba-codegen`, which lowers the pinned Bot API 10.5.0 documented IR (`research/p0/cpp/documented-ir.json`) through a validated resolved contract to a deterministic experimental SDK crate (426 objects, 194 methods; tagged unions, Payload/Requester traits, a Transport-pluggable `Client`, multipart form fields and body rendering; see [`docs/codegen.md`](docs/codegen.md)). The C++ extractor in `research/p0/cpp/extractor/` builds observed IR from pinned TDLib Clang dumps; `check_evidence` verifies 21,056 properties of the semantic diff. Test-only Rust and Python JSON Schema validators run synthetic (104 rows) and vendored official Draft 7 suites offline; remaining modeling divergences are recorded as incidents, not hidden. The real Cargo.lock was audited against the pinned Rust toolchain and is included; this records dependency resolution, not approval of a production backend. Python package versions are pinned but wheel hashes are not. Tracked, replayable research harnesses and permitted outputs are under [`research/`](research/README.md); raw captures and third-party checkouts remain excluded. Lean contains draft vocabulary and abstract proved models (decimal normalization incl. uniqueness, coverage counters), not a verified Telegram contract or Rust refinement proof.

```sh
cargo run --offline --locked --bin tba-codegen -- \
  --input research/p0/cpp/documented-ir.json --out target/codegen-out
```

## Layout

- `src/`: one Rust package; evidence types, CLI, resolved-contract lowering and the experimental `tba-codegen` backend.
- `verification/`: independent Lean/Lake project; draft specification, obligations and audit entrypoint.
- `spec/`: original project specification (unchanged); future wire-format decisions tracked separately.
- `docs/`: architecture, P0, licensing, trust boundaries, runbooks and decision log.
- `inventory/`: source candidates; not downloaded snapshots.
- `fixtures/`, `incidents/`, `decisions/`: explicit empty evidence/decision stores and policies.
- `integrations/gpl/`: reserved separate licensing/build boundary; no GPL-dependent implementation yet.
- `research/`: first-party P0 harnesses, manifests and permitted results; external checkouts and raw documentation are not vendored.

## License

MIT for original project code and documentation unless specifically marked otherwise. GPL-dependent integrations will be separately licensed under the compatible GPL terms required by their dependencies and by project policy. See [licensing](docs/licensing.md). Third-party material retains its original terms; no upstream sources are redistributed in this archive.

P0 used read-only GETs for public documentation and read-only source research. No Bot API request to `api.telegram.org`, credential, upstream write/issue, publication or live conformance test was performed.

## Independent differential testing

See [dependency inventory](docs/dependencies.md), [testing policy](docs/differential.md), [spec addendum](spec/reuse-differential-v0.1.1.md), and [validation record](docs/bootstrap-validation.md).

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
```

The strict candidate gate has observed validator divergences and execution errors; this is not a verified release. On this branch the offline differential jobs are green in CI — synthetic and vendored official Draft 7 corpora run through three independent lanes with honest denominators (unsupported boundaries recorded, never silently dropped) — while known modeling divergences remain recorded as incidents in `research/coverage-ledger.json`. Source-linked proofs remain blocked and the bootstrap check is not a P0 release gate. Review the local lock and dependency/license evidence before claiming reproducibility. The known mismatches must not be hidden to get green CI.

# TBA Schema

**Independent Rust tooling for comparing Telegram Bot API contracts.** The
public version is a research bootstrap, with a small Lean vocabulary and a
status CLI; it is not a verified Telegram contract or a shipping extractor.

[Telorite](https://github.com/Telorite) · [CI](https://github.com/Telorite/tba-schema/actions/workflows/ci.yml) · [Русский README](README.ru.md) · [P0 tasks](docs/p0.md) · [License](LICENSE)

**Status:** 0.1.1 / P0 research. Bot API 10.5 is reported by the public docs,
not accepted as a contract or confirmed as a cloud deployment. Official
OpenAPI is unconfirmed; P1 remains blocked on P0-07.

See the [P0 report (RU)](docs/p0-report.ru.md), [project specification](spec/project-v0.1.ru.md)
and [agent policy](AGENTS.md).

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

## Getting started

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

The CLI exposes only help, version and bootstrap status. All extraction, conversion, incident persistence and conformance commands in the design are **proposed**, not implemented. The Rust package contains draft Serde evidence types and a Clap CLI. Test-only Rust and Python JSON Schema validators ran synthetic and pinned Draft 7 suites; known disagreements remain open and the strict differential gate is red. The real Cargo.lock was audited against the pinned Rust toolchain and is included in this P0.1 change; this records dependency resolution, not approval of a production backend. Python package versions are pinned but wheel hashes are not. Tracked, replayable research harnesses and permitted outputs are under [`research/`](research/README.md); raw captures and third-party checkouts remain excluded. Lean contains a small draft vocabulary and abstract theorems, not a verified Telegram contract or Rust refinement proof.

## Layout

- `src/`: one Rust package; evidence types and minimal CLI.
- `verification/`: independent Lean/Lake project; draft specification, obligations and audit entrypoint.
- `spec/`: original project specification (unchanged); future wire-format decisions tracked separately.
- `docs/`: architecture, P0, licensing, trust boundaries, runbooks and decision log.
- `inventory/`: source candidates; not downloaded snapshots.
- `fixtures/`, `incidents/`, `decisions/`: fixtures and research record policies.
- `integrations/gpl/`: reserved separate licensing/build boundary; no GPL-dependent implementation yet.
- `research/`: first-party P0 harnesses, manifests and permitted results; external checkouts and raw documentation are not vendored.

## License

MIT for original project code and documentation unless specifically marked otherwise. GPL-dependent integrations will be separately licensed under the compatible GPL terms required by their dependencies and by project policy. See [licensing](docs/licensing.md). Third-party material retains its original terms; no upstream sources are redistributed in this archive.

P0 used read-only GETs for public documentation and read-only source research. No Bot API request to `api.telegram.org`, credential, upstream write/issue or live conformance test was used in the P0 research.

## Independent differential testing

See [dependency inventory](docs/dependencies.md), [testing policy](docs/differential.md), [spec addendum](spec/reuse-differential-v0.1.1.md), and [validation record](docs/bootstrap-validation.md).

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
```

The strict candidate gate has observed validator divergences and execution errors; this is not a verified release. A historical isolated run passed bootstrap Rust and Lean checks; the latest P0.1 rerun passed Rust checks but stopped at Lean because `lake` was unavailable (`docs/p0-report.ru.md`). Source-linked proofs remain blocked and the bootstrap check is not a P0 release gate. Review the local lock and dependency/license evidence before claiming reproducibility. The known mismatches must not be hidden to get green CI.

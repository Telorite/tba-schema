# TBA Schema

Independent Rust tooling for extracting, comparing and validating Telegram Bot API contracts, with a Lean specification and source-linked verification planned.

**Status: 0.1.1, reuse-first bootstrap / P0 not yet executed.** Target Bot API 10.5 is a project target, not a verified claim about current deployments. No official OpenAPI, upstream snapshots, accepted API facts, live observations or SDK compatibility guarantees are bundled.

[Русский README](README.ru.md) · [Project specification (RU, original)](spec/project-v0.1.ru.md) · [Agent policy](AGENTS.md) · [P0 tasks](docs/p0.md)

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

The CLI exposes only help, version and bootstrap status. All extraction, conversion, incident persistence and conformance commands in the design are **proposed**, not implemented. The Rust package contains draft Serde evidence types and a Clap CLI. A test-only Rust JSON Schema validator and two independent Python validation engines exercise a synthetic Draft 7 corpus. Direct pins are exact; Cargo.lock is deliberately absent until actual Cargo resolution. The broader inventory is research, not bundled dependencies. Lean contains a small draft vocabulary and elementary model theorems, not a verified Telegram contract or Rust refinement proof.

## Layout

- `src/`: one Rust package; evidence types and minimal CLI.
- `verification/`: independent Lean/Lake project; draft specification, obligations and audit entrypoint.
- `spec/`: original project specification (unchanged); future wire-format decisions tracked separately.
- `docs/`: architecture, P0, licensing, trust boundaries, runbooks and decision log.
- `inventory/`: source candidates; not downloaded snapshots.
- `fixtures/`, `incidents/`, `decisions/`: explicit empty evidence/decision stores and policies.
- `integrations/gpl/`: reserved separate licensing/build boundary; no GPL-dependent implementation yet.

## License

MIT for original project code and documentation unless specifically marked otherwise. GPL-dependent integrations will be separately licensed under the compatible GPL terms required by their dependencies and by project policy. See [licensing](docs/licensing.md). Third-party material retains its original terms; no upstream sources are redistributed in this archive.

Explicit dependency provisioning uses the network; no Telegram API operation, credential, external repository write, publication or live test was performed during archive creation.

## Independent differential testing

See [dependency inventory](docs/dependencies.md), [testing policy](docs/differential.md), [spec addendum](spec/reuse-differential-v0.1.1.md), and [validation record](docs/bootstrap-validation.md).

```sh
PYTHON=.venv/bin/python ./scripts/differential.sh
```

The strict candidate gate currently has observed Python validator divergences; this is not a verified release. Resolve/review the lock before claiming reproducibility; no Rust or Lean compiler was available during archive creation. The partial Python run and individual incident evidence are retained. The known mismatches must not be hidden to get green CI.

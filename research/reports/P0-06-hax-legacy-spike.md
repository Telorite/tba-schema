# P0-06 Hax legacy Lean candidate — pin and blocked execution

Date: 2026-12-02 UTC. Research-only. No project dependency was added and no
source-linked proof was produced.

## Candidate pin

- Repository: `https://github.com/pereq-dev/hax`
- Detached source revision: `7e86dc5a5aed5ac161028efb6bf8d5ef863231ca`
- Workspace version: `0.5.0`; Cargo edition 2024; declared Rust minimum 1.88.
- Repository `LICENSE` declares Apache-2.0. Its SHA-256 is
  `9a50bad5a51e0ad726ea3a7f4b7b758e1b4d1784e6abefe1367f5bf01e972725`.
- `Cargo.lock` SHA-256:
  `99486e70db771a3428c6e91b04a306e906216f53d1a03d3893b397d6d0190efd`.
- `flake.lock` SHA-256:
  `e809390be0abdaadb058bed994dd30eaff5dfabc47d25b7be889d215244a5938`.
- `rust-toolchain.toml` SHA-256:
  `bece893d3b879930c23b20619a28a0a8fb4276d7cb032d961f84800fc922b176`;
  it pins `nightly-2025-11-08` plus `rustc-dev`, `llvm-tools-preview`,
  `rust-analysis`, `rust-src`, and `rustfmt`.
- README SHA-256:
  `acb40b3bf6a1cbe20017ec49090f4b2500bb8b5ddaaa9aee687f5a369695ff32`.

The checkout is ignored under `target/research/p0-hax/hax/`; it is not part
of the project workspace or dependency graph.

## What the pin documents

At this revision Hax labels `cargo hax into lean` (Charon + Aeneas) as the
recommended Lean backend and `cargo hax into legacy-lean` as the legacy route
using the Hax engine directly. The Rust-engine README further says phases and
printing run in the Rust engine, while importing frontend output is by default
delegated to the OCaml engine. Therefore this is a distinct backend candidate,
not evidence of an independent source extractor or proof pipeline.

The pinned README's manual setup requires a C compiler, opam, rustup, Node.js,
and jq; its documented setup creates an opam 5.4.1 switch. A Nix flake is also
present and locked, but no Nix build or tool installation was attempted.

## Offline license-audit attempt

Command, from the pinned checkout:

```sh
TMPDIR=/home/chechulin/Downloads/tba-schema-bootstrap-v0.1.1/tba-schema/target/tmp \
  CARGO_NET_OFFLINE=true cargo +stable deny check licenses
```

Exit 1: Cargo metadata could not resolve the uncached `extension-traits`
package for `hax-frontend-exporter`. This is a dependency-resolution blocker,
not a license denial; the transitive license graph was not audited. The
captured output is `target/research/p0-hax/hax-license-audit-offline.log`,
SHA-256
`cbecb3d49f6158fb9ed4b5654c915582abd09d241a345d586312c424c7ab9980`.
Hax's repository `deny.toml` allows, among others, LGPL-2.0/2.1, ISC and
BSD-3-Clause for its stated engine dependencies; those allowances are not
project approvals and require review against the project's licensing policy.

## Execution and disposition

No `cargo hax into legacy-lean` invocation was made. The pinned Rust toolchain,
complete offline dependency cache, OCaml/opam engine environment, and complete
license audit are not established. The prior two Aeneas translations of the
actual `src/evidence.rs` remain failures. No Hax output, Lean theorem, or
source-linked Rust refinement exists.

Status: exact source is now pinned for research, but the alternative extraction
spike remains blocked. Any provisioning/build-and-run attempt should be a
separately bounded, explicitly prepared offline experiment after dependency and
license review; this report does not select Hax or authorize P1.

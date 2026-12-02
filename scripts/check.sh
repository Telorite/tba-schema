#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
export CARGO_NET_OFFLINE=true
export RUSTUP_AUTO_INSTALL=0
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --offline -- -D warnings
cargo test --workspace --locked --offline
(cd verification
  # Lexical guard is only a supplement to kernel checking and axiom audit.
  if grep -REn '\b(sorry|admit|axiom)\b' TbaSchema --include='*.lean'; then
    echo 'Forbidden proof escape or axiom declaration; review required' >&2
    exit 1
  fi
  lake build
  audit=$(lake env lean TbaSchema/Audit.lean)
  printf '%s\n' "$audit"
  for theorem in unknown_not_absent unknown_has_no_evidence required_rejects_absence optional_nonnullable_rejects_null optional_nonnullable_accepts_absence; do
    grep -Fx "'TbaSchema.$theorem' does not depend on any axioms" <<< "$audit" >/dev/null
  done
)

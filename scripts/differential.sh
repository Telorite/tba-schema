#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
export CARGO_NET_OFFLINE=true RUSTUP_AUTO_INSTALL=0
export CARGO_TARGET_DIR="$PWD/target"
cargo build --locked --offline --example schema_oracle
"${PYTHON:-python3}" differential/run.py --rust-bin target/debug/examples/schema_oracle --report artifacts/differential.json

#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Explicit network phase; never run from offline check scripts.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
if [[ ! -f Cargo.lock ]]; then
  cargo generate-lockfile
fi
cargo fetch --locked
python3 -m venv .venv
.venv/bin/python -m pip install -r differential/requirements.txt
.venv/bin/python -m pip check

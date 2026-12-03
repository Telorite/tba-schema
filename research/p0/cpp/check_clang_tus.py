#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Re-run Clang syntax/semantic analysis for the 9 Bot API server TUs."""

import json
import os
import shlex
import subprocess
from pathlib import Path


ROOT = Path(
    os.environ.get(
        "TBA_CPP_RESEARCH_ROOT",
        Path(__file__).resolve().parents[3] / "target/research/p0-cpp",
    )
)
REPO = ROOT / "telegram-bot-api"
DB = ROOT / "build-server" / "compile_commands.json"
OUT = ROOT / "clang-parse"
OUT.mkdir(exist_ok=True)
CLANGXX = os.environ.get("CLANGXX", "/usr/bin/clang++")

entries = json.loads(DB.read_text())
target = "/telegram-bot-api/telegram-bot-api/"
entries = [entry for entry in entries if target in entry["file"]]
rows = []
for entry in entries:
    argv = entry.get("arguments") or shlex.split(entry["command"])
    cleaned = []
    skip = False
    for arg in argv:
        if skip:
            skip = False
            continue
        if arg == "-o":
            skip = True
            continue
        if arg == "-c":
            continue
        cleaned.append(arg)
    proc = subprocess.run(
        cleaned + ["-fsyntax-only"],
        cwd=entry["directory"],
        text=True,
        capture_output=True,
    )
    name = Path(entry["file"]).name
    (OUT / f"{name}.stdout").write_text(proc.stdout)
    (OUT / f"{name}.stderr").write_text(proc.stderr)
    errors = [
        line for line in proc.stderr.splitlines() if ": error:" in line
    ]
    rows.append(
        {
            "file": str(Path(entry["file"]).resolve().relative_to(REPO.resolve())),
            "exit": proc.returncode,
            "diagnostic_errors": len(errors),
            "error_lines": errors,
        }
    )

report = {
    "compiler": subprocess.check_output(
        [CLANGXX, "--version"], text=True
    ).splitlines()[0],
    "compile_database": str(DB),
    "denominator": len(entries),
    "rows": rows,
}
(OUT / "report.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))

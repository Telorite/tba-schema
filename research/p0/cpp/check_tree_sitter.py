#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Parse the 9 server TUs and 2 targeted headers with tree-sitter-cpp."""

import hashlib
import json
import os
from importlib.metadata import version
from pathlib import Path

from tree_sitter import Language, Parser
import tree_sitter_cpp


ROOT = Path(
    os.environ.get(
        "TBA_CPP_RESEARCH_ROOT",
        Path(__file__).resolve().parents[3] / "target/research/p0-cpp",
    )
)
SRC = ROOT / "telegram-bot-api" / "telegram-bot-api"
OUT = ROOT / "tree-sitter-real.json"
files = sorted(SRC.glob("*.cpp")) + [SRC / "Client.h", SRC / "Query.h"]
parser = Parser(Language(tree_sitter_cpp.language()))
rows = []
for path in files:
    data = path.read_bytes()
    tree = parser.parse(data)
    errors = []
    missing = []
    stack = [tree.root_node]
    while stack:
        node = stack.pop()
        if node.type == "ERROR":
            errors.append(
                {
                    "start_point": list(node.start_point),
                    "end_point": list(node.end_point),
                    "text": data[node.start_byte : node.end_byte]
                    .decode("utf-8", "replace")[:160],
                }
            )
        if node.is_missing:
            missing.append(
                {
                    "type": node.type,
                    "point": list(node.start_point),
                }
            )
        stack.extend(node.children)
    rows.append(
        {
            "file": str(path.relative_to(ROOT / "telegram-bot-api")),
            "bytes": len(data),
            "sha256": hashlib.sha256(data).hexdigest(),
            "root_has_error": tree.root_node.has_error,
            "error_nodes": len(errors),
            "missing_nodes": len(missing),
            "sample_errors": errors[:4],
            "sample_missing": missing[:4],
        }
    )

report = {
    "tree_sitter_version": version("tree-sitter"),
    "tree_sitter_cpp_version": version("tree-sitter-cpp"),
    "denominator": len(rows),
    "rows": rows,
}
OUT.write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))

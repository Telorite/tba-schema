#!/usr/bin/env python3
"""Replay DIFF-009 directly from its pinned, local suite fixture."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

import run_official_suite as runner

CASE_DESCRIPTION = "remote HTTP ref with nested absolute ref"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--suite-root",
        type=Path,
        default=runner.ROOT / "target/research/JSON-Schema-Test-Suite",
    )
    parser.add_argument(
        "--rust-bin",
        type=Path,
        default=runner.ROOT / "target/debug/examples/_p0_official_suite_oracle",
    )
    args = parser.parse_args()
    suite = args.suite_root.resolve()
    try:
        actual_commit = runner.verify_pinned_suite(suite)
    except (ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))

    suite_file = suite / "validation/tests/id-legacy.json"
    suite_data = json.loads(suite_file.read_text(encoding="utf-8"))
    case = next(
        item for item in suite_data["tests"]
        if item["description"] == CASE_DESCRIPTION
    )
    expected = [test["valid"] for test in case["tests"]]
    rust_bin = args.rust_bin.resolve()
    results = {
        "python-jsonschema": runner.py_reference(case),
        "fastjsonschema": runner.py_compiled(case),
        "rust-jsonschema": runner.rust(case, rust_bin),
    }
    resources = runner.compiled_external_map(case)
    report = {
        "suite_commit": actual_commit,
        "suite_file": "validation/tests/id-legacy.json",
        "case": CASE_DESCRIPTION,
        "expected": expected,
        "results": results,
        "indexed_suite_resources": sorted(resources),
        "network": "disabled; unresolved URIs raise",
    }
    print(json.dumps(report, sort_keys=True))
    return 0 if all(value == expected for value in results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())

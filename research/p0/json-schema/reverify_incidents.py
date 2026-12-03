#!/usr/bin/env python3
"""Re-run the minimized DIFF-001–009 occurrences without changing dispositions."""
import argparse
import hashlib
import importlib.metadata as metadata
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "differential"))
import run as synthetic_runner  # noqa: E402

import run_official_suite as suite_runner  # noqa: E402

SYNTHETIC_OCCURRENCES = {
    "DIFF-001": ("literal-number", "5f20cfe43e97145ced733fac70dd61284b5ae9fd6793ff9bf428d20c67103d72"),
    "DIFF-002": ("const-bool-number", "ab63304b4f9b1aa1d51e61febd1f7e4f406d403cdf27b4321167e9fc8e3395d9"),
    "DIFF-003": ("enum-bool-number", "286f20ab6ce1a8c343720381f0d45eedf5eadde6aa8b74adfd6fdaf614c71669"),
    "DIFF-004": ("multiple-decimal", "2b1eb3186b8a6be359adef5ad371896fa53000e1a252bcaa28e1524f95e83c8a"),
    "DIFF-005": ("negative-min", "291e9ad3b9631cf29417dcecacf7110e4068dc4d31c031e03dd29d5baba55c50"),
}
REFERENCE_GROUPS = (
    ("anchor-legacy.json", "Location-independent identifier"),
    ("anchor-legacy.json", "Location-independent identifier with base URI change in subschema"),
    ("anchor-legacy.json", "Reference an anchor with a non-relative URI"),
    ("anchor-legacy.json", "URN base URI with URN and anchor ref"),
    ("anchor-legacy.json", "anchor within remote ref"),
    ("anchor-legacy.json", "Location-independent identifier in remote ref"),
    ("anchor-legacy.json", "$ref to $ref finds detached $anchor"),
    ("id-legacy.json", "refs with relative uris and defs"),
    ("id-legacy.json", "relative refs with absolute uris and defs"),
    ("id-legacy.json", "URN ref with nested pointer ref"),
)


def observe(function, case):
    try:
        return {"results": function(case)}
    except Exception as error:  # Retain execution failures as distinct outcomes.
        return {"error": type(error).__name__, "detail": str(error)[:300]}


def lanes(case, rust_bin, *, synthetic=False):
    if synthetic:
        return {
            "python-jsonschema": observe(synthetic_runner.python_reference, case),
            "fastjsonschema": observe(synthetic_runner.python_compiled, case),
            "rust-jsonschema": observe(
                lambda item: synthetic_runner.rust_reference(item, rust_bin), case
            ),
        }
    return {
        "python-jsonschema": observe(suite_runner.py_reference, case),
        "fastjsonschema": observe(suite_runner.py_compiled, case),
        "rust-jsonschema": observe(
            lambda item: suite_runner.rust(item, rust_bin), case
        ),
    }


def load_suite_case(suite, file_name, description):
    path = suite / "validation/tests" / file_name
    data = json.loads(path.read_text(encoding="utf-8"))
    case = next(item for item in data["tests"] if item["description"] == description)
    return path, case


def returns(entry, expected):
    return entry == {"results": expected}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--suite-root",
        type=Path,
        default=ROOT / "target/research/JSON-Schema-Test-Suite",
    )
    parser.add_argument(
        "--rust-bin",
        type=Path,
        default=ROOT / "target/debug/examples/_p0_official_suite_oracle",
    )
    parser.add_argument(
        "--synthetic-rust-bin",
        type=Path,
        default=ROOT / "target/debug/examples/schema_oracle",
    )
    parser.add_argument(
        "--report",
        type=Path,
        default=ROOT / "target/research/incident-reverification.json",
        help="write a new report; does not overwrite retained evidence",
    )
    args = parser.parse_args()
    suite = args.suite_root.resolve()
    rust_bin = args.rust_bin.resolve()
    synthetic_rust_bin = args.synthetic_rust_bin.resolve()
    try:
        actual_commit = suite_runner.verify_pinned_suite(suite)
    except (ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    if not rust_bin.is_file():
        parser.error(f"Rust oracle binary not found: {rust_bin}")
    if not synthetic_rust_bin.is_file():
        parser.error(f"Synthetic Rust oracle binary not found: {synthetic_rust_bin}")

    raw_synthetic = (ROOT / "fixtures/differential/draft7.json").read_bytes()
    synthetic_cases = {case["id"]: case for case in json.loads(raw_synthetic)}
    synthetic = {}
    for incident, (case_id, expected_fingerprint) in SYNTHETIC_OCCURRENCES.items():
        case = synthetic_cases[case_id]
        fingerprint = hashlib.sha256(
            (case["schema_json"] + "\n" + case["instance_json"]).encode()
        ).hexdigest()
        if fingerprint != expected_fingerprint:
            parser.error(f"{incident} fixture fingerprint changed: {fingerprint}")
        values = lanes(case, synthetic_rust_bin, synthetic=True)
        synthetic[incident] = {
            "fixture_id": case_id,
            "occurrence_sha256": fingerprint,
            "expected": case["expected"],
            "engines": values,
        }

    multiple_path, multiple_case = load_suite_case(
        suite, "multipleOf.json", "multipleOf number"
    )
    multiple_test = next(
        test for test in multiple_case["tests"]
        if test["description"] == "-4.5 is multiple of 1.5"
    )
    diff006_case = {**multiple_case, "tests": [multiple_test]}
    diff006 = {
        "suite_file": "validation/tests/multipleOf.json",
        "suite_file_sha256": hashlib.sha256(multiple_path.read_bytes()).hexdigest(),
        "group": multiple_case["description"],
        "test": multiple_test["description"],
        "expected": [multiple_test["valid"]],
        "engines": lanes(diff006_case, rust_bin),
    }

    nul_path, nul_case = load_suite_case(
        suite, "const.json", "nul characters in strings"
    )
    diff007 = {
        "suite_file": "validation/tests/const.json",
        "suite_file_sha256": hashlib.sha256(nul_path.read_bytes()).hexdigest(),
        "group": nul_case["description"],
        "expected": [test["valid"] for test in nul_case["tests"]],
        "engines": lanes(nul_case, rust_bin),
    }

    diff008_groups = []
    for file_name, description in REFERENCE_GROUPS:
        path, case = load_suite_case(suite, file_name, description)
        diff008_groups.append(
            {
                "suite_file": f"validation/tests/{file_name}",
                "suite_file_sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                "group": description,
                "expected": [test["valid"] for test in case["tests"]],
                "engines": lanes(case, rust_bin),
            }
        )

    nested_path, nested_case = load_suite_case(
        suite, "id-legacy.json", "remote HTTP ref with nested absolute ref"
    )
    diff009 = {
        "suite_file": "validation/tests/id-legacy.json",
        "suite_file_sha256": hashlib.sha256(nested_path.read_bytes()).hexdigest(),
        "group": nested_case["description"],
        "expected": [test["valid"] for test in nested_case["tests"]],
        "engines": lanes(nested_case, rust_bin),
        "network": "disabled; only suite-provided resources are registered",
    }

    reproduced = {}
    synthetic_patterns = {
        "DIFF-001": (False, True, False),
        "DIFF-002": (False, True, False),
        "DIFF-003": (False, True, False),
        "DIFF-004": (False, True, True),
        "DIFF-005": (False, False, True),
    }
    for incident, (reference, compiled, rust) in synthetic_patterns.items():
        engines = synthetic[incident]["engines"]
        reproduced[incident] = (
            engines["python-jsonschema"] == {"results": reference}
            and engines["fastjsonschema"] == {"results": compiled}
            and engines["rust-jsonschema"] == {"results": rust}
        )

    reproduced["DIFF-006"] = (
        returns(diff006["engines"]["python-jsonschema"], [True])
        and returns(diff006["engines"]["fastjsonschema"], [True])
        and returns(diff006["engines"]["rust-jsonschema"], [False])
    )
    expected_nul = diff007["expected"]
    reproduced["DIFF-007"] = (
        returns(diff007["engines"]["python-jsonschema"], expected_nul)
        and "error" in diff007["engines"]["fastjsonschema"]
        and returns(diff007["engines"]["rust-jsonschema"], expected_nul)
    )
    reproduced["DIFF-008"] = all(
        returns(row["engines"]["python-jsonschema"], row["expected"])
        and "error" in row["engines"]["fastjsonschema"]
        and returns(row["engines"]["rust-jsonschema"], row["expected"])
        for row in diff008_groups
    )
    expected_nested = diff009["expected"]
    reproduced["DIFF-009"] = all(
        returns(diff009["engines"][name], expected_nested)
        for name in ("python-jsonschema", "fastjsonschema", "rust-jsonschema")
    )

    report = {
        "scope": "focused re-execution of recorded occurrences; no disposition or validator selection",
        "suite_commit": actual_commit,
        "python": sys.version.split()[0],
        "packages": {
            name: metadata.version(name)
            for name in (
                "jsonschema",
                "fastjsonschema",
                "attrs",
                "referencing",
                "rpds-py",
                "jsonschema-specifications",
            )
        },
        "synthetic_corpus_sha256": hashlib.sha256(raw_synthetic).hexdigest(),
        "synthetic": synthetic,
        "official_suite": {
            "DIFF-006": diff006,
            "DIFF-007": diff007,
            "DIFF-008": diff008_groups,
            "DIFF-009": diff009,
        },
        "documented_observation_reproduced": reproduced,
    }
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"report={args.report} sha256={hashlib.sha256(args.report.read_bytes()).hexdigest()}")
    return 0 if all(reproduced.values()) else 1


if __name__ == "__main__":
    raise SystemExit(main())

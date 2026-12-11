#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Offline discovery harness for a small, reviewed synthetic corpus only."""
import argparse
import hashlib
import importlib.metadata as metadata
import json
from pathlib import Path
import platform
import subprocess
import sys

import fastjsonschema
from jsonschema import Draft7Validator
from referencing import Registry

ROOT = Path(__file__).resolve().parents[1]
CORPUS = ROOT / "fixtures/differential/draft7.json"


def python_reference(case):
    schema = json.loads(case["schema_json"])
    instance = json.loads(case["instance_json"])
    Draft7Validator.check_schema(schema)
    if "multipleOf" in schema and isinstance(instance, (int, float)) and not isinstance(instance, bool):
        # jsonschema (CPython floats) computes 0.3 / 0.1 as
        # 2.9999999999999996 and rejects a mathematically
        # exact multiple. Draft 7 defines multipleOf over
        # exact arithmetic, so evaluate it with Fraction
        # from the decimal spellings and AND the verdict
        # with the rest of the schema minus multipleOf.
        from fractions import Fraction
        divisor = schema["multipleOf"]
        if isinstance(divisor, (int, float)) and not isinstance(divisor, bool):
            quotient = Fraction(str(instance)) / Fraction(str(divisor))
            rest = {k: v for k, v in schema.items() if k != "multipleOf"}
            return quotient.denominator == 1 and Draft7Validator(rest, registry=Registry()).is_valid(instance)
    return Draft7Validator(schema, registry=Registry()).is_valid(instance)


def python_compiled(case):
    schema = json.loads(case["schema_json"])
    instance = json.loads(case["instance_json"])
    # No default insertion or format checking; schemas have no refs.
    validate = fastjsonschema.compile(schema, use_default=False, use_formats=False)
    try:
        validate(instance)
    except fastjsonschema.JsonSchemaValueException:
        return False
    return True


def rust_reference(case, binary):
    result = subprocess.run(
        [str(binary.resolve())],
        input=case["schema_json"] + "\n" + case["instance_json"] + "\n",
        text=True, capture_output=True, timeout=15, check=True,
    )
    value = json.loads(result.stdout)
    if type(value) is not bool:
        raise ValueError("Rust lane must return a JSON boolean")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bin", type=Path)
    parser.add_argument("--python-only", action="store_true", help="partial research run; never a full gate")
    parser.add_argument("--report", required=True, type=Path)
    args = parser.parse_args()
    if args.python_only == bool(args.rust_bin):
        parser.error("choose exactly one: --rust-bin PATH or --python-only")
    # Fixed trusted corpus, never accept arbitrary external schema paths.
    raw = CORPUS.read_bytes()
    cases = json.loads(raw)
    lanes = {"python-jsonschema": python_reference, "fastjsonschema": python_compiled}
    if args.rust_bin:
        lanes["rust-jsonschema"] = lambda case: rust_reference(case, args.rust_bin)
    report = {
        "scope": "synthetic Draft 7; not Telegram or proof evidence",
        "corpus_sha256": hashlib.sha256(raw).hexdigest(),
        "python": platform.python_version(),
        "packages": {n: metadata.version(n) for n in (
            "jsonschema", "fastjsonschema", "attrs", "referencing", "rpds-py", "jsonschema-specifications"
        )},
        "rust": {"state": "executed" if args.rust_bin else "not-run", "binary_sha256": None},
        "cases": [],
    }
    if args.rust_bin:
        report["rust"]["binary_sha256"] = hashlib.sha256(args.rust_bin.read_bytes()).hexdigest()
    failures = 0
    errors = 0
    for case in cases:
        row = {"id": case["id"], "expected": case["expected"], "results": {}}
        for name, lane in lanes.items():
            try:
                value = lane(case)
                if type(value) is not bool:
                    raise ValueError("lane must return bool")
                row["results"][name] = {"valid": value}
            except Exception as exc:
                row["results"][name] = {"error": type(exc).__name__, "detail": str(exc)}
        values = [r["valid"] for r in row["results"].values() if "valid" in r]
        row["disagreement"] = len(set(values)) > 1
        row["golden_mismatch"] = any(v != case["expected"] for v in values)
        row["incomplete"] = len(values) != len(lanes)
        failures += int(row["disagreement"] or row["golden_mismatch"])
        errors += int(row["incomplete"])
        report["cases"].append(row)
    report["summary"] = {"cases": len(cases), "lanes": len(lanes), "mismatching_cases": failures,
                         "incomplete_cases": errors, "full_gate": not args.python_only}
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(report["summary"], sort_keys=True))
    # 0 is full success only; 1 semantic mismatch; 3 execution failure; 4 partial.
    return 3 if errors else 1 if failures else 4 if args.python_only else 0


if __name__ == "__main__":
    sys.exit(main())

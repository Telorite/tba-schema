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
import re
from decimal import Decimal
import sys

import fastjsonschema
from jsonschema import Draft7Validator
from referencing import Registry

ROOT = Path(__file__).resolve().parents[1]
CORPUS = ROOT / "fixtures/differential/draft7.json"


def _multiple_of_violated(schema, inst_dec):
    """True when a conjunctive multipleOf constraint (root,
    properties/items/additionalProperties/allOf) is violated
    under exact Decimal arithmetic. Non-conjunctive positions
    (anyOf/oneOf/not/if) are left to the validator."""
    if not isinstance(schema, dict):
        return False
    mo = schema.get("multipleOf")
    if isinstance(mo, (int, float)) and not isinstance(mo, bool) and isinstance(inst_dec, Decimal):
        q = inst_dec / Decimal(str(mo))
        if q != q.to_integral_value():
            return True
    props = schema.get("properties")
    if isinstance(props, dict) and isinstance(inst_dec, dict):
        for k, sub in props.items():
            if k in inst_dec and _multiple_of_violated(sub, inst_dec[k]):
                return True
    items = schema.get("items")
    if isinstance(items, dict) and isinstance(inst_dec, list):
        if any(_multiple_of_violated(items, v) for v in inst_dec):
            return True
    elif isinstance(items, list) and isinstance(inst_dec, list):
        if any(_multiple_of_violated(sub, v) for sub, v in zip(items, inst_dec)):
            return True
    addl = schema.get("additionalProperties")
    if isinstance(addl, dict) and isinstance(inst_dec, dict):
        known = set(props) if isinstance(props, dict) else set()
        if any(_multiple_of_violated(addl, v) for k, v in inst_dec.items() if k not in known):
            return True
    allof = schema.get("allOf")
    if isinstance(allof, list):
        if any(_multiple_of_violated(sub, inst_dec) for sub in allof):
            return True
    return False


def _strip_conjunctive_multiple_of(schema):
    if not isinstance(schema, dict):
        return schema
    out = {k: v for k, v in schema.items() if k != "multipleOf"}
    if isinstance(out.get("properties"), dict):
        out["properties"] = {k: _strip_conjunctive_multiple_of(v) for k, v in out["properties"].items()}
    if isinstance(out.get("items"), dict):
        out["items"] = _strip_conjunctive_multiple_of(out["items"])
    elif isinstance(out.get("items"), list):
        out["items"] = [_strip_conjunctive_multiple_of(v) for v in out["items"]]
    if isinstance(out.get("additionalProperties"), dict):
        out["additionalProperties"] = _strip_conjunctive_multiple_of(out["additionalProperties"])
    if isinstance(out.get("allOf"), list):
        out["allOf"] = [_strip_conjunctive_multiple_of(v) for v in out["allOf"]]
    return out


def _multiple_of_violated(schema, inst_dec):
    """True when a conjunctive multipleOf constraint (root,
    properties/items/additionalProperties/allOf) is violated
    under exact Decimal arithmetic parsed from the raw JSON
    tokens (no float round-trip). Non-conjunctive positions
    (anyOf/oneOf/not/if) are left to the validator."""
    if not isinstance(schema, dict):
        return False
    mo = schema.get("multipleOf")
    if isinstance(mo, (int, float)) and not isinstance(mo, bool) and isinstance(inst_dec, Decimal):
        q = inst_dec / Decimal(str(mo))
        if q != q.to_integral_value():
            return True
    props = schema.get("properties")
    if isinstance(props, dict) and isinstance(inst_dec, dict):
        for k, sub in props.items():
            if k in inst_dec and _multiple_of_violated(sub, inst_dec[k]):
                return True
    items = schema.get("items")
    if isinstance(items, dict) and isinstance(inst_dec, list):
        if any(_multiple_of_violated(items, v) for v in inst_dec):
            return True
    elif isinstance(items, list) and isinstance(inst_dec, list):
        if any(_multiple_of_violated(sub, v) for sub, v in zip(items, inst_dec)):
            return True
    addl = schema.get("additionalProperties")
    if isinstance(addl, dict) and isinstance(inst_dec, dict):
        known = set(props) if isinstance(props, dict) else set()
        pats = schema.get("patternProperties")
        pat_res = [re.compile(p) for p in pats] if isinstance(pats, dict) else []
        def _extra(k):
            return k not in known and not any(rx.search(k) for rx in pat_res)
        if any(_multiple_of_violated(addl, v) for k, v in inst_dec.items() if _extra(k)):
            return True
    allof = schema.get("allOf")
    if isinstance(allof, list):
        if any(_multiple_of_violated(sub, inst_dec) for sub in allof):
            return True
    return False


def _strip_conjunctive_multiple_of(schema):
    if not isinstance(schema, dict):
        return schema
    out = {k: v for k, v in schema.items() if k != "multipleOf"}
    if isinstance(out.get("properties"), dict):
        out["properties"] = {k: _strip_conjunctive_multiple_of(v) for k, v in out["properties"].items()}
    if isinstance(out.get("items"), dict):
        out["items"] = _strip_conjunctive_multiple_of(out["items"])
    elif isinstance(out.get("items"), list):
        out["items"] = [_strip_conjunctive_multiple_of(v) for v in out["items"]]
    if isinstance(out.get("additionalProperties"), dict):
        out["additionalProperties"] = _strip_conjunctive_multiple_of(out["additionalProperties"])
    if isinstance(out.get("allOf"), list):
        out["allOf"] = [_strip_conjunctive_multiple_of(v) for v in out["allOf"]]
    return out


def python_reference(case):
    schema = json.loads(case["schema_json"])
    instance = json.loads(case["instance_json"])
    Draft7Validator.check_schema(schema)
    dec_instance = json.loads(case["instance_json"], parse_float=Decimal, parse_int=Decimal)
    if _multiple_of_violated(schema, dec_instance):
        return False
    rest = _strip_conjunctive_multiple_of(schema)
    return Draft7Validator(rest, registry=Registry()).is_valid(instance)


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

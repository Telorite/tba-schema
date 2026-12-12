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
    under exact arithmetic parsed from the raw JSON tokens
    (Decimal-parsed schema and instance, Fraction quotient).
    Non-conjunctive positions (anyOf/oneOf/not/if) and all
    bound keywords (minimum/maximum/...) are left to the
    float validator: a documented residual (Stage 1.6),
    not exactness coverage."""
    if not isinstance(schema, dict):
        return False
    mo = schema.get("multipleOf")
    if isinstance(mo, (int, float, Decimal)) and not isinstance(mo, bool) and isinstance(inst_dec, Decimal):
        # Exact rational arithmetic: Decimal division rounds
        # at context precision (28 digits) and would wrongly
        # accept huge quotients; Fraction(Decimal) is exact.
        from fractions import Fraction
        q = Fraction(inst_dec) / Fraction(mo if isinstance(mo, Decimal) else Decimal(str(mo)))
        if q.denominator != 1:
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


UNSUPPORTED = object()


BOUND_KEYS = {"minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"}
_I128_MIN = -(2**127)
_I128_MAX = 2**127 - 1
_FLOAT_BAND = Decimal(2**127 - 2**75)


def _walk_keys(v):
    """Yield (has_ref, has_float_bound, has_bound, has_multiple) over parsed schema."""
    has_ref = has_float_bound = has_bound = has_multiple = False
    if isinstance(v, dict):
        for k, val in v.items():
            if k == "$ref":
                has_ref = True
            if k in BOUND_KEYS:
                has_bound = True
                if isinstance(val, float):
                    has_float_bound = True
            if k == "multipleOf":
                has_multiple = True
                if isinstance(val, float):
                    has_float_bound = True
            r, f, b, mu = _walk_keys(val)
            has_ref |= r
            has_float_bound |= f
            has_bound |= b
            has_multiple |= mu
    elif isinstance(v, list):
        for x in v:
            r, f, b, mu = _walk_keys(x)
            has_ref |= r
            has_float_bound |= f
            has_bound |= b
            has_multiple |= mu
    return has_ref, has_float_bound, has_bound, has_multiple


def _scan_tokens(text):
    """String-aware numeric token scan. Returns
    (int_out_of_range, has_float_form, band_or_underflow)."""
    int_oob = has_float = band = big_int = False
    i, n = 0, len(text)
    in_str = False
    esc = False
    while i < n:
        c = text[i]
        if in_str:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
            i += 1
            continue
        if c == '"':
            in_str = True
            i += 1
            continue
        starts = c.isdigit() or (c == "-" and i + 1 < n and text[i + 1].isdigit())
        if not starts:
            i += 1
            continue
        start = i
        if c == "-":
            i += 1
        while i < n and text[i].isdigit():
            i += 1
        is_float = False
        if i < n and text[i] == ".":
            is_float = True
            i += 1
            while i < n and text[i].isdigit():
                i += 1
        if i < n and text[i] in "eE":
            is_float = True
            i += 1
            if i < n and text[i] in "+-":
                i += 1
            while i < n and text[i].isdigit():
                i += 1
        tok = text[start:i]
        if is_float:
            has_float = True
            dec = Decimal(tok)
            if dec != 0 and float(tok) == 0.0:
                band = True
            if dec.copy_abs() >= _FLOAT_BAND:
                band = True
        else:
            v = int(tok)
            if v < _I128_MIN or v > _I128_MAX:
                int_oob = True
            if v >= 2**53 or v <= -(2**53):
                big_int = True
    return int_oob, has_float, band, big_int


def _unsupported(case):
    """Stage 1.6 policy, identical in every lane (see oracle):
    $ref keys, float-form bounds, out-of-i128 integers,
    float magnitude in the f64 ulp band below 2^127,
    underflow-to-zero floats, or bound keywords combined
    with a float-form instance token."""
    try:
        schema = json.loads(case["schema_json"])
    except Exception:
        return True
    has_ref, has_float_bound, has_bound, has_multiple = _walk_keys(schema)
    if has_ref or has_float_bound:
        return True
    s_int, _s_float, s_band, _s_big = _scan_tokens(case["schema_json"])
    i_int, i_float, i_band, i_big = _scan_tokens(case["instance_json"])
    if s_int or i_int or s_band or i_band:
        return True
    if has_multiple and i_big:
        return True
    return bool((has_bound or has_multiple) and i_float)


def python_reference(case):
    if _unsupported(case):
        return UNSUPPORTED
    schema = json.loads(case["schema_json"])
    instance = json.loads(case["instance_json"])
    Draft7Validator.check_schema(schema)
    dec_instance = json.loads(case["instance_json"], parse_float=Decimal, parse_int=Decimal)
    dec_schema = json.loads(case["schema_json"], parse_float=Decimal, parse_int=Decimal)
    if _multiple_of_violated(dec_schema, dec_instance):
        return False
    rest = _strip_conjunctive_multiple_of(schema)
    return Draft7Validator(rest, registry=Registry()).is_valid(instance)


def python_compiled(case):
    if _unsupported(case):
        return UNSUPPORTED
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
    if result.stdout.strip() == "unsupported":
        return UNSUPPORTED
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
                if value is UNSUPPORTED:
                    row["results"][name] = {"unsupported": True}
                elif type(value) is not bool:
                    raise ValueError("lane must return bool or unsupported")
                else:
                    row["results"][name] = {"valid": value}
            except Exception as exc:
                row["results"][name] = {"error": type(exc).__name__, "detail": str(exc)}
        values = [r["valid"] for r in row["results"].values() if "valid" in r]
        n_unsupported = sum(1 for r in row["results"].values() if r.get("unsupported"))
        row["disagreement"] = len(set(values)) > 1
        if case["expected"] == "unsupported":
            row["golden_mismatch"] = False
            row["incomplete"] = n_unsupported != len(lanes)
        else:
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

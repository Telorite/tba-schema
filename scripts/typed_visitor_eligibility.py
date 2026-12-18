#!/usr/bin/env python3
"""Analyze which declared union fields could be typed before selecting a member.

The result is a conservative schema-level screen, never a migration approval.
It does not infer a runtime's acceptance of fields absent from a member.
"""

import argparse
import hashlib
import json
from pathlib import Path

FROZEN_IR = Path(__file__).resolve().parents[1] / "research/p0/cpp/documented-ir.json"


def index_unique(items, key):
    index = {}
    for item in items:
        name = item[key]
        if name in index:
            raise ValueError(f"duplicate {key}: {name}")
        index[name] = item
    return index


def object_data(obj):
    # The canonical documented IR nests object data. The older SDK export
    # stores the same declarations directly and calls union items elements.
    return obj.get("data", obj)


def wire_type(ty):
    # Keep wire details (including constraints). Tag constants are dispatched
    # separately; never collapse nor infer scalar shapes from their field names.
    return json.dumps(ty, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def analyze(ir_bytes, union_name):
    objects = index_unique(json.loads(ir_bytes)["objects"], "name")
    union = object_data(objects[union_name])
    elements = union.get("items", union.get("elements", []))
    if union["kind"] != "elements" or union.get("fields") or not elements:
        raise ValueError(f"{union_name}: expected a nonempty union")
    members = {}
    for name, element in index_unique(elements, "name").items():
        if element["kind"] != "reference":
            raise ValueError(f"{union_name}: unsupported member {name}")
        member = object_data(objects[name])
        if member["kind"] != "fields" or member.get("elements") or member.get("items"):
            raise ValueError(f"{name}: expected declared object fields")
        members[name] = index_unique(member["fields"], "name")

    entries = []
    for field in sorted({field for fields in members.values() for field in fields}):
        scoped = {name: fields[field] for name, fields in members.items() if field in fields}
        missing = sorted(members.keys() - scoped.keys())
        variants = {}
        for name, spec in scoped.items():
            variants.setdefault(wire_type(spec["type"]), []).append(name)
        required = sorted(name for name, spec in scoped.items() if spec["required"])
        optional = sorted(scoped.keys() - set(required))
        blockers = []
        if missing:
            blockers.append("undeclared_policy_unproven")
        if len(variants) != 1:
            blockers.append("member_wire_types_differ")
        entries.append({
            "field": field,
            "wire_types": [
                {"wire_type": json.loads(key), "declared_in": sorted(names)}
                for key, names in sorted(variants.items())
            ],
            "declared_in": sorted(scoped),
            "post_route_type_candidates": sorted(scoped),
            "requires": required,
            "optional": optional,
            "not_declared": missing,
            "undeclared_policy": "unknown_ignored_or_forbidden" if missing else "not_applicable",
            "requiredness_varies": bool(required and optional),
            "pre_route_type_candidate": not blockers,
            "blockers": blockers,
        })
    # Even common fields need parity across runtime unknown/duplicate/null
    # handling, field order, format semantics and nested member decoding.
    return {
        "union": union_name,
        "ir_sha256": hashlib.sha256(ir_bytes).hexdigest(),
        "members": sorted(members),
        "migration_approved": False,
        "fields": entries,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("union")
    parser.add_argument("--ir", type=Path, default=FROZEN_IR)
    args = parser.parse_args()
    print(json.dumps(analyze(args.ir.read_bytes(), args.union), indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()

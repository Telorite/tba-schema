#!/usr/bin/env python3
"""Generate the full machine-readable semantic diff (SEMANTIC-DIFF.json)
plus the Markdown summary (SEMANTIC-DIFF.md) between a predecessor
summary JSON and a successor summary JSON.

Usage: gen_semantic_diff.py <predecessor.json> <successor.json> <out_dir>
Every changed fact and every added/removed diagnostic is listed with
before/after values; nothing is truncated. Categories are assigned by
deterministic heuristics; unknown shapes land in "unclassified" so a
reviewer can spot them instead of silently accepting a diff.
"""
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path


def flatten(doc):
    out = {}
    for o in doc["objects"]:
        if o["data"]["kind"] == "fields":
            for f in o["data"]["fields"]:
                out[f"{o['name']}.{f['name']}"] = {
                    "owner": o["name"],
                    "field": f["name"],
                    "type": f["type"],
                    "required": f.get("required"),
                    "description": f.get("description", ""),
                }
        elif o["data"]["kind"] == "elements":
            out[o["name"]] = {
                "owner": o["name"],
                "field": "<elements>",
                "type": o["data"],
                "required": None,
                "description": o.get("description", ""),
            }
    for m in doc["methods"]:
        for a in m["args"]:
            out[f"{m['name']}.{a['name']}"] = {
                "owner": m["name"],
                "field": a["name"],
                "type": a["type"],
                "required": a.get("required"),
                "description": a.get("description", ""),
            }
        out[f"{m['name']}<ret>"] = {
            "owner": m["name"],
            "field": "<return>",
            "type": m["return_type"],
            "required": None,
            "description": m.get("description", ""),
        }
    return out


def has_const(ty):
    if isinstance(ty, dict):
        if "const" in ty:
            return True
        return any(has_const(v) for v in ty.values())
    if isinstance(ty, list):
        return any(has_const(v) for v in ty)
    return False


def classify(name, before, after):
    if name == "RichText":
        return "union-form-preserved"
    if has_const(after) and not has_const(before):
        return "discriminator-const"
    bt, at = before["type"], after["type"]
    if isinstance(bt, dict) and isinstance(at, dict):
        b_one = bt.get("one_of") or []
        a_one = at.get("one_of") or []
        if b_one and not a_one:
            return "false-enum-removed"
        if at.get("kind") == "integer" and bt.get("kind") == "integer":
            if set(a_one) - set(b_one) == {0}:
                return "sentinel-zero"
            if set(b_one) < set(a_one):
                return "numeric-enum-arithmetic"
        # Integer always-const captured as singleton one_of.
        if bt.get("kind") == "integer" and not b_one and len(a_one) == 1:
            return "integer-const-captured"
        # Bounds newly captured from HTML range statements.
        if any(bt.get(k) is None and at.get(k) is not None for k in ("min", "max", "min_len", "max_len")) and not b_one and not a_one:
            return "bounds-captured"
        if at.get("default") is not None and bt.get("default") is None and len(a_one) > len(b_one):
            return "enum+default-captured"
        if at.get("default") is not None and bt.get("default") is None:
            return "default-captured"
        if at.get("kind") == "string" and set(b_one) < set(a_one):
            return "enum-value-captured"
    return "unclassified"


def main():
    pred_path, succ_path, out_dir = sys.argv[1], sys.argv[2], Path(sys.argv[3])
    pred = json.loads(Path(pred_path).read_text())
    succ = json.loads(Path(succ_path).read_text())
    fa, fb = flatten(pred), flatten(succ)

    changes = []
    for key in sorted(set(fa) | set(fb)):
        before, after = fa.get(key), fb.get(key)
        if before is not None and after is not None:
            if before["type"] == after["type"] and before["required"] == after["required"]:
                continue
        changes.append({
            "field": key,
            "category": classify(key, before or {"type": None}, after or {"type": None}),
            "before_type": None if before is None else before["type"],
            "after_type": None if after is None else after["type"],
            "before_required": None if before is None else before["required"],
            "after_required": None if after is None else after["required"],
            "description": (after or before or {}).get("description", ""),
        })

    def diag_key(d):
        return (d.get("owner", ""), d.get("field", ""), d.get("kind", ""), d.get("message", ""))

    da = {diag_key(d): d for d in pred.get("diagnostics", [])}
    db = {diag_key(d): d for d in succ.get("diagnostics", [])}
    diag_changes = {
        "added": [db[k] for k in sorted(db.keys() - da.keys())],
        "removed": [da[k] for k in sorted(da.keys() - db.keys())],
    }

    def count_bool_default_true(doc):
        n = 0
        text = json.dumps(doc)
        return text.count('"default": true')

    report = {
        "predecessor_sha256": hashlib.sha256(Path(pred_path).read_bytes()).hexdigest(),
        "successor_sha256": hashlib.sha256(Path(succ_path).read_bytes()).hexdigest(),
        "counts": {
            "objects": len(succ["objects"]),
            "methods": len(succ["methods"]),
            "changed_facts": len(changes),
            "by_category": dict(sorted(Counter(c["category"] for c in changes).items())),
            "diagnostics_added": len(diag_changes["added"]),
            "diagnostics_removed": len(diag_changes["removed"]),
        },
        "positive_controls": {
            "bool_default_true_predecessor": count_bool_default_true(pred),
            "bool_default_true_successor": count_bool_default_true(succ),
            "objects_predecessor": len(pred["objects"]),
            "objects_successor": len(succ["objects"]),
            "methods_predecessor": len(pred["methods"]),
            "methods_successor": len(succ["methods"]),
        },
        "changes": changes,
        "diagnostic_changes": diag_changes,
    }

    (out_dir / "SEMANTIC-DIFF.json").write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n")

    cats = report["counts"]["by_category"]
    lines = [
        "# Semantic diff vs predecessor provider (snapshot 2d8be93c…)",
        "",
        "Full machine-readable diff: `SEMANTIC-DIFF.json` (every changed fact",
        "and diagnostic with before/after values; generated by",
        "`gen_semantic_diff.py`, never hand-truncated).",
        "",
        "| Category | Count |",
        "|---|---|",
    ]
    for cat, n in cats.items():
        lines.append(f"| {cat} | {n} |")
    lines.append(f"| **total changed facts** | **{len(changes)}** |")
    lines.append("")
    disc = [c["field"] for c in changes if c["category"] == "discriminator-const"]
    lines.append(f"Discriminator const fields ({len(disc)}): " + ", ".join(disc))
    lines.append("")
    other = [c for c in changes if c["category"] != "discriminator-const"]
    lines.append("## Non-discriminator changes (detail)")
    lines.append("")
    lines.append("| Field | Category | Before | After |")
    lines.append("|---|---|---|---|")
    for c in other:
        lines.append(
            f"| {c['field']} | {c['category']} | `{json.dumps(c['before_type'], ensure_ascii=False)[:120]}` | `{json.dumps(c['after_type'], ensure_ascii=False)[:120]}` |"
        )
    lines.append("")
    lines.append("## Diagnostic changes")
    lines.append("")
    for d in diag_changes["added"]:
        lines.append(f"- added `{d['owner']}.{d['field']}:{d['kind']}` — {d['message']}")
    for d in diag_changes["removed"]:
        lines.append(f"- removed `{d['owner']}.{d['field']}:{d['kind']}` — {d['message']}")
    if not diag_changes["added"] and not diag_changes["removed"]:
        lines.append("- none")
    lines.append("")
    pc = report["positive_controls"]
    lines.append(
        f"Positive controls: Bool default-true occurrences "
        f"{pc['bool_default_true_predecessor']} -> {pc['bool_default_true_successor']}; "
        f"objects {pc['objects_predecessor']} -> {pc['objects_successor']}; "
        f"methods {pc['methods_predecessor']} -> {pc['methods_successor']}."
    )
    lines.append("")
    un = cats.get("unclassified", 0)
    lines.append(f"Unexplained changes: {un}.")
    lines.append("")
    (out_dir / "SEMANTIC-DIFF.md").write_text("\n".join(lines))
    print(f"changes={len(changes)} by_category={cats} diag_added={len(diag_changes['added'])} diag_removed={len(diag_changes['removed'])}")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Measure API-surface parity between our generated SDK and teloxide-fork.

Inputs are (a) the generated `lib.rs` from `tba-codegen` over the pinned
documented IR and (b) a local teloxide-fork checkout (not vendored here;
CI does not run this script). The comparison is structural and lexical:
top-level type/payload names and struct field names, extracted with
stdlib-only parsers. It is a baseline incident inventory, not a proof of
semantic parity: type representations, serde mappings and wire behaviour
are compared in later slices.

Usage:
  target/debug/tba-codegen --input research/p0/cpp/documented-ir.json \
      --out target/codegen-out
  python3 scripts/codegen_parity.py \
      --generated target/codegen-out/lib.rs \
      --fork /path/to/teloxide-fork \
      --ir research/p0/cpp/documented-ir.json \
      --out research/codegen-parity-report.json
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

DEF_RE = re.compile(r"^pub (?:struct|enum|type) (\w+)")
FIELD_RE = re.compile(r"^\s+pub (?:r#)?([A-Za-z_][A-Za-z0-9_]*)\s*:")
PAYLOAD_RE = re.compile(r"pub\s+([A-Z][A-Za-z0-9_]*)\s*\(")


def _strip_raw(name: str) -> str:
    return name[2:] if name.startswith("r#") else name


def parse_generated(text: str):
    """Return {name: {"kind": ..., "kind_name": ..., "fields": [...]}}."""
    defs = {}
    current = None
    for line in text.splitlines():
        m = DEF_RE.match(line)
        if m:
            name = m.group(1)
            kind = line.split()[1]
            defs[name] = {"kind": kind, "fields": []}
            current = name
            continue
        if current is not None:
            if line.rstrip() == "}":
                current = None
                continue
            fm = FIELD_RE.match(line)
            if fm and defs[current]["kind"] == "struct":
                defs[current]["fields"].append(_strip_raw(fm.group(1)))
    return defs


def parse_fork_structs(text: str):
    """Extract pub struct names + field names from one teloxide source file.

    Definitions may be macro-indented (e.g. bitflags! and macro_rules!
    bodies), so leading whitespace is allowed and the closing brace must
    return to the struct's own indentation level.
    """
    defs = {}
    current = None
    current_indent = 0
    struct_re = re.compile(r"^(\s*)pub struct (\w+)")
    for line in text.splitlines():
        sm = struct_re.match(line)
        if sm:
            current = sm.group(2)
            current_indent = len(sm.group(1))
            defs.setdefault(current, [])
            continue
        if current is not None:
            stripped = line.lstrip()
            indent = len(line) - len(stripped)
            if indent == current_indent and stripped.rstrip() == "}":
                current = None
                continue
            fm = FIELD_RE.match(line)
            if fm:
                defs[current].append(_strip_raw(fm.group(1)))
    return defs


def parse_fork(fork: Path):
    core = fork / "crates" / "teloxide-core" / "src"
    types_dir = core / "types"
    payloads_dir = core / "payloads"
    if not types_dir.is_dir() or not payloads_dir.is_dir():
        raise SystemExit(f"teloxide-fork layout not found under {core}")
    fork_types = {}
    for path in sorted(types_dir.rglob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="ignore")
        rel = path.relative_to(types_dir).as_posix()
        for name, fields in parse_fork_structs(text).items():
            fork_types.setdefault(name, {"fields": fields, "file": rel})
        for m in re.finditer(r"^\s*pub enum (\w+)", text, re.M):
            fork_types.setdefault(m.group(1), {"fields": [], "file": rel})
        for m in re.finditer(r"^\s*pub type (\w+)", text, re.M):
            fork_types.setdefault(m.group(1), {"fields": [], "file": rel})
        # Macro-generated types: rich_text_link!(Name, Variant, field)
        # defines pub struct Name { pub text, pub field }.
        for m in re.finditer(r"^\s*rich_text_link!\(\s*(\w+)\s*,\s*\w+\s*,\s*(\w+)", text, re.M):
            fork_types.setdefault(m.group(1), {"fields": ["text", m.group(2)], "file": rel})
        # rich_text_wrapper! { Name => Variant, ... } defines
        # pub struct Name { pub text: Box<RichText> } for each entry.
        for block in re.finditer(r"rich_text_wrapper!\s*\{(.*?)\n\}", text, re.S):
            for name in re.findall(r"([A-Z][A-Za-z0-9_]*)\s*=>", block.group(1)):
                fork_types.setdefault(name, {"fields": ["text"], "file": rel})
        # rich_text_block!(A, B, C) defines pub struct each { pub text: RichText }.
        for m in re.finditer(r"^\s*rich_text_block!\(\s*([A-Z][A-Za-z0-9_]*(?:\s*,\s*[A-Z][A-Za-z0-9_]*)*)", text, re.M):
            for name in re.split(r"\s*,\s*", m.group(1)):
                fork_types.setdefault(name, {"fields": ["text"], "file": rel})
    fork_payloads = {}
    for path in sorted(payloads_dir.glob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="ignore")
        for m in PAYLOAD_RE.finditer(text):
            name = m.group(1)
            # Fields: pub name: Type lines inside the impl_payload! block.
            fields = [
                _strip_raw(fm.group(1))
                for fm in (FIELD_RE.match(l) for l in text.splitlines())
                if fm
            ]
            fork_payloads.setdefault(name, {"fields": fields, "file": path.name})
    return fork_types, fork_payloads


def _pascal(s: str) -> str:
    if any(not c.isalnum() for c in s):
        parts = re.split(r"[^A-Za-z0-9]+", s)
        return "".join(p[:1].upper() + p[1:] for p in parts if p)
    return s[:1].upper() + s[1:]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generated", type=Path, required=True, help="generated lib.rs")
    parser.add_argument("--fork", type=Path, required=True, help="teloxide-fork checkout")
    parser.add_argument("--ir", type=Path, required=True, help="documented-ir.json (classifies generated defs)")
    parser.add_argument("--out", type=Path, required=True, help="report.json to write")
    args = parser.parse_args()

    generated = parse_generated(args.generated.read_text(encoding="utf-8"))
    fork_types, fork_payloads = parse_fork(args.fork)
    ir_methods, ir_objects = [], []
    if args.ir:
        ir = json.loads(args.ir.read_text(encoding="utf-8"))
        ir_methods = ir.get("methods", [])
        ir_objects = ir.get("objects", [])

    gen_names = set(generated)
    fork_type_names = set(fork_types)
    fork_payload_names = set(fork_payloads)

    shared_types = sorted(gen_names & fork_type_names)
    field_diffs = {}
    for name in shared_types:
        gen_fields = set(generated[name]["fields"])
        fork_fields = set(fork_types[name]["fields"])
        only_gen = sorted(gen_fields - fork_fields)
        only_fork = sorted(fork_fields - gen_fields)
        if only_gen or only_fork:
            field_diffs[name] = {
                "only_generated": only_gen,
                "only_fork": only_fork,
            }

    payload_diffs = {}
    shared_payloads = sorted(gen_names & fork_payload_names)
    for name in shared_payloads:
        gen_fields = set(generated[name]["fields"])
        fork_fields = set(fork_payloads[name]["fields"])
        only_gen = sorted(gen_fields - fork_fields)
        only_fork = sorted(fork_fields - gen_fields)
        if only_gen or only_fork:
            payload_diffs[name] = {
                "only_generated": only_gen,
                "only_fork": only_fork,
            }

    try:
        fork_commit = subprocess.run(
            ["git", "-C", str(args.fork), "rev-parse", "HEAD"],
            capture_output=True, text=True, timeout=10, check=True,
        ).stdout.strip()
    except Exception:
        fork_commit = "unavailable"
    report = {
        "scope": "structural name/field parity baseline: generated SDK vs teloxide-fork public API surface (not wire semantics)",
        "fork_commit": fork_commit,
        "generated_defs": len(generated),
        "fork_types": len(fork_types),
        "fork_payloads": len(fork_payloads),
        "shared_type_names": len(shared_types),
        "types_only_in_generated": sorted(gen_names - fork_type_names - fork_payload_names),
        "types_only_in_fork": sorted(fork_type_names - gen_names),
        "shared_payload_names": len(shared_payloads),
        "payloads_only_in_generated": sorted(
            p
            for p in ((_pascal(m["name"]) for m in ir_methods))
            if p not in fork_payload_names
        ) if ir_methods else [],
        "objects_only_in_generated": sorted(
            o["name"] for o in ir_objects if o["name"] not in fork_type_names
        ) if ir_objects else [],
        "payloads_in_fork_missing_in_generated": sorted(
            fork_payload_names - gen_names
        ),
        "generated_return_aliases": sorted(
            n for n in gen_names if n.endswith("Return")
        ),
        "field_diffs_shared_types": field_diffs,
        "field_diffs_shared_payloads": payload_diffs,
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, indent=2, ensure_ascii=False, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    print(json.dumps({
        "generated_defs": report["generated_defs"],
        "fork_types": report["fork_types"],
        "fork_payloads": report["fork_payloads"],
        "shared_type_names": report["shared_type_names"],
        "types_only_in_fork": len(report["types_only_in_fork"]),
        "types_only_in_generated": len(report["types_only_in_generated"]),
        "shared_payload_names": report["shared_payload_names"],
        "payloads_in_fork_missing_in_generated": len(
            report["payloads_in_fork_missing_in_generated"]
        ),
        "field_diff_types": len(field_diffs),
        "field_diff_payloads": len(payload_diffs),
    }, sort_keys=True))
    print(f"wrote {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

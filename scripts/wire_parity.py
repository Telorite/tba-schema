#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Wire-parity fixtures: generated payload serde surface vs teloxide-fork.

Lexical comparison (not a wire-behaviour proof): for every payload shared
between the generated SDK and the fork, compare (a) the set of JSON wire
field names (serde renames applied) and (b) required-vs-optional mapping
(fork `required {}`/`optional {}` macro blocks vs our `Option<T>` +
skip_serializing_if). Divergences are recorded as incidents with
categories; the script exits 0 only when there are none, so it can gate
future slices once the baseline is clean.

Usage (offline; fork is a local checkout, not fetched):
  target/debug/tba-codegen --input research/p0/cpp/documented-ir.json \
      --out target/codegen-out
  python3 scripts/wire_parity.py \
      --generated target/codegen-out/lib.rs \
      --fork /path/to/teloxide-fork \
      --out research/wire-parity-report.json
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

PAYLOAD_DECL_RE = re.compile(r"^\s*pub\s+([A-Z][A-Za-z0-9_]*)\s*\(([A-Za-z0-9_]+Setters)\)\s*=>")
FIELD_RE = re.compile(r"^\s+pub\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)\s*:")
RENAME_RE = re.compile(r'#\[serde\(rename\s*=\s*"([^"]+)"')
GEN_STRUCT_RE = re.compile(r"^pub struct (\w+)")
GEN_FIELD_RE = re.compile(r"^\s+pub\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*(.+?),?\s*$")


def _strip_raw(name: str) -> str:
    return name[2:] if name.startswith("r#") else name


def parse_fork_type_registry(fork: Path):
    """name -> set of wire field names for pub structs/enums in types/**.

    Untagged enum variants contribute the union of their struct-variant
    fields. Used to expand #[serde(flatten)] payload fields to their
    actual wire names (e.g. TargetMessage {chat_id, message_id,
    inline_message_id}); tuple/newtype structs yield no named fields and
    callers fall back to the flattened field's own name.
    """
    types_dir = fork / "crates" / "teloxide-core" / "src" / "types"
    registry = {}
    if not types_dir.is_dir():
        return registry
    for path in sorted(types_dir.rglob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="ignore")
        current = None
        current_indent = 0
        current_kind = ""
        in_variant = False
        pending_rename = None
        for line in text.splitlines():
            sm = re.match(r"^(\s*)pub (struct|enum) (\w+)", line)
            if sm:
                current = sm.group(3)
                current_kind = sm.group(2)
                current_indent = len(sm.group(1))
                registry.setdefault(current, set())
                in_variant = False
                pending_rename = None
                continue
            if current is None:
                continue
            stripped = line.lstrip()
            indent = len(line) - len(stripped)
            if indent == current_indent and stripped.rstrip() == "}":
                current = None
                continue
            rm = RENAME_RE.search(line)
            if rm and "serde(" in line:
                pending_rename = rm.group(1)
                continue
            if re.match(r"^\s*[A-Z][A-Za-z0-9_]*\s*\{\s*$", line):
                in_variant = True
                continue
            fm = FIELD_RE.match(line)
            if not fm and current_kind == "enum" and in_variant:
                # Enum variant fields have no `pub` marker.
                fm = re.match(r"^\s+(?:pub\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:", line)
            if fm:
                ident = _strip_raw(fm.group(1))
                wire = pending_rename or (ident[:-1] if ident.endswith("_") else ident)
                registry[current].add(wire)
                pending_rename = None
                continue
            if in_variant and stripped.rstrip() in ("},", "}"):
                in_variant = False
    return registry


def _flatten_wire_names(type_text: str, registry):
    base = re.sub(r"[^A-Za-z0-9_:]", " ", type_text)
    for token in base.split():
        name = token.rsplit("::", 1)[-1]
        fields = registry.get(name)
        if fields:
            return sorted(fields)
    return None


def parse_fork_payloads(fork: Path):
    payloads_dir = fork / "crates" / "teloxide-core" / "src" / "payloads"
    if not payloads_dir.is_dir():
        raise SystemExit(f"teloxide-fork payloads not found under {payloads_dir}")
    registry = parse_fork_type_registry(fork)
    out = {}
    for path in sorted(payloads_dir.glob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="ignore")
        current = None
        section = None
        pending_rename = None
        pending_flatten = False
        for line in text.splitlines():
            m = PAYLOAD_DECL_RE.match(line)
            if m:
                current = m.group(1)
                out.setdefault(current, {"required": {}, "optional": {}, "file": path.name})
                section = None
                pending_rename = None
                pending_flatten = False
                continue
            if current is None:
                continue
            stripped = line.strip()
            if stripped == "required {":
                section = "required"
                pending_rename = None
                pending_flatten = False
                continue
            if stripped == "optional {":
                section = "optional"
                pending_rename = None
                pending_flatten = False
                continue
            if "#[serde(flatten)]" in line:
                pending_flatten = True
                continue
            rm = RENAME_RE.search(line)
            if rm and "serde(" in line:
                pending_rename = rm.group(1)
                continue
            fm = FIELD_RE.match(line)
            if fm and section in ("required", "optional"):
                ident = _strip_raw(fm.group(1))
                if pending_flatten:
                    expanded = _flatten_wire_names(line.split(":", 1)[1] if ":" in line else "", registry)
                    if expanded:
                        for wire in expanded:
                            out[current][section][wire] = ident
                    else:
                        wire = pending_rename or (ident[:-1] if ident.endswith("_") else ident)
                        out[current][section][wire] = ident
                else:
                    # Fork codegen: a trailing '_' on a keyword field becomes
                    # a serde rename without the underscore (type_ -> "type").
                    wire = pending_rename or (ident[:-1] if ident.endswith("_") else ident)
                    out[current][section][wire] = ident
                pending_rename = None
                pending_flatten = False
            if stripped == "}" and section is not None:
                # Block close at macro indentation ends the section; the
                # payload itself ends at the macro's closing brace, which
                # the next PAYLOAD_DECL_RE (or EOF) handles.
                section = None
                pending_rename = None
                pending_flatten = False
    return out


def parse_generated(text: str):
    """name -> {wire_name: {"ident":..., "optional": bool}} for payload structs."""
    out = {}
    current = None
    pending_rename = None
    skip_next = False
    for line in text.splitlines():
        m = GEN_STRUCT_RE.match(line)
        if m:
            current = m.group(1)
            out.setdefault(current, {})
            pending_rename = None
            continue
        if current is None:
            continue
        if line.rstrip() == "}":
            current = None
            continue
        rm = RENAME_RE.search(line)
        if rm and "serde(" in line:
            pending_rename = rm.group(1)
            skip_next = "skip_serializing_if" in line
            continue
        if "skip_serializing_if" in line:
            skip_next = True
            continue
        fm = GEN_FIELD_RE.match(line)
        if fm:
            ident = _strip_raw(fm.group(1))
            ty = fm.group(2).replace(" ", "")
            wire = pending_rename or ident
            out[current][wire] = {
                "ident": ident,
                "optional": ty.startswith("Option<"),
                "skip_serializing": skip_next,
            }
            pending_rename = None
            skip_next = False
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generated", type=Path, required=True)
    parser.add_argument("--fork", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    try:
        fork_commit = subprocess.run(
            ["git", "-C", str(args.fork), "rev-parse", "HEAD"],
            capture_output=True, text=True, timeout=10, check=True,
        ).stdout.strip()
    except Exception:
        fork_commit = "unavailable"

    generated = parse_generated(args.generated.read_text(encoding="utf-8"))
    fork = parse_fork_payloads(args.fork)

    # Generated payloads are the structs that exist in both (by name);
    # generated-only defs (types, return aliases) are excluded here.
    shared = sorted(set(generated) & set(fork))
    incidents = []
    for name in sorted(set(fork) - set(generated)):
        incidents.append({
            "payload": name, "category": "missing_payload_in_generated",
            "detail": f"fork payload {name} ({fork[name]['file']}) has no generated payload",
        })
    for name in shared:
        gen = generated[name]
        fork_req = fork[name]["required"]
        fork_opt = fork[name]["optional"]
        fork_wire = {**fork_req, **fork_opt}
        for wire in sorted(set(fork_wire) - set(gen)):
            incidents.append({
                "payload": name, "category": "wire_field_missing_in_generated",
                "field": wire, "detail": f"fork wire field {wire!r} absent in generated {name}",
            })
        for wire in sorted(set(gen) - set(fork_wire)):
            incidents.append({
                "payload": name, "category": "wire_field_extra_in_generated",
                "field": wire, "detail": f"generated wire field {wire!r} absent in fork {name}",
            })
        for wire, ident in sorted(fork_req.items()):
            if wire in gen and gen[wire]["optional"]:
                incidents.append({
                    "payload": name, "category": "optionality_mismatch",
                    "field": wire,
                    "detail": f"fork requires {wire!r} ({ident}) but generated marks it optional",
                })
        for wire, ident in sorted(fork_opt.items()):
            if wire in gen and not gen[wire]["optional"]:
                incidents.append({
                    "payload": name, "category": "optionality_mismatch",
                    "field": wire,
                    "detail": f"fork optional {wire!r} ({ident}) but generated marks it required",
                })

    report = {
        "scope": "lexical wire parity: payload field names (serde wire names) and required/optional mapping, generated SDK vs teloxide-fork",
        "fork_commit": fork_commit,
        "fork_payloads": len(fork),
        "generated_payloads": len(
            [n for n in generated if n in fork]
        ),
        "shared_payloads": len(shared),
        "incidents": incidents,
        "incident_count": len(incidents),
    }
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(
        json.dumps(report, indent=2, ensure_ascii=False, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    from collections import Counter
    print(json.dumps({
        "fork_payloads": len(fork),
        "shared": len(shared),
        "incidents": len(incidents),
        "by_category": dict(Counter(i["category"] for i in incidents)),
    }, sort_keys=True))
    print(f"wrote {args.out}")
    return 1 if incidents else 0


if __name__ == "__main__":
    sys.exit(main())

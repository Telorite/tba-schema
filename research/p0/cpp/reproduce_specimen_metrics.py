#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Recompute the selected AST measurements from saved Clang dumps and source."""

import json
from importlib.metadata import version
import os
from pathlib import Path

from tree_sitter import Language, Parser
import tree_sitter_cpp


ROOT = Path(
    os.environ.get(
        "TBA_CPP_RESEARCH_ROOT",
        Path(__file__).resolve().parents[3] / "target/research/p0-cpp",
    )
)
REPO = ROOT / "telegram-bot-api"
CLIENT = REPO / "telegram-bot-api" / "Client.cpp"
CLANG_AST = ROOT / "clang-ast"
CPP_LS_DATA = ROOT / "cpp_ls-diagnostics" / "selected-definitions.json"
CPP_LS_GUARDS = ROOT / "cpp_ls-diagnostics" / "selected-guard-references.json"
OUTPUT = ROOT / "specimen-metrics.json"

source = CLIENT.read_bytes()
lines = source.splitlines(keepends=True)
line_starts = []
pos = 0
for line in lines:
    line_starts.append(pos)
    pos += len(line)


def source_line(offset):
    lo, hi = 0, len(line_starts)
    while lo < hi:
        mid = (lo + hi) // 2
        if line_starts[mid] <= offset:
            lo = mid + 1
        else:
            hi = mid
    return lo


def read_json_sequence(path):
    text = path.read_text()
    decoder = json.JSONDecoder()
    pos = 0
    roots = []
    while pos < len(text):
        while pos < len(text) and text[pos].isspace():
            pos += 1
        if pos == len(text):
            break
        item, pos = decoder.raw_decode(text, pos)
        roots.append(item)
    return roots


def walk(node, ancestors=()):
    if not isinstance(node, dict):
        return
    yield node, ancestors
    for child in node.get("inner", []):
        yield from walk(child, ancestors + (node,))


def first_string(node):
    if not isinstance(node, dict):
        return None
    if node.get("kind") == "StringLiteral":
        return node.get("value", "").strip('"')
    for child in node.get("inner", []):
        value = first_string(child)
        if value is not None:
            return value
    return None


def ast_location_line(node):
    loc = node.get("range", {}).get("begin", {})
    if "expansionLoc" in loc:
        loc = loc["expansionLoc"]
    if "line" in loc:
        return loc["line"]
    if "offset" in loc:
        return source_line(loc["offset"])
    return None


parser = Parser(Language(tree_sitter_cpp.language()))
ts_tree = parser.parse(source)


def tree_node_at(needle, expected_type):
    start = source.index(needle)
    node = ts_tree.root_node.descendant_for_byte_range(start, start + len(needle))
    while node is not None and node.type != expected_type:
        node = node.parent
    return node


def tree_fields(record_name):
    node = tree_node_at(f"class Client::{record_name}".encode(), "class_specifier")
    result = []
    if node is None:
        return result
    stack = [node]
    while stack:
        current = stack.pop()
        if current.type == "call_expression":
            function = current.child_by_field_name("function")
            args = current.child_by_field_name("arguments")
            if function is not None and source[function.start_byte:function.end_byte] == b"object":
                if args is not None:
                    first = next((child for child in args.named_children), None)
                    if first is not None and first.type == "string_literal":
                        key = source[first.start_byte:first.end_byte].decode().strip('"')
                        result.append({"key": key, "line": source_line(first.start_byte)})
        stack.extend(current.children)
    return sorted(result, key=lambda x: (x["line"], x["key"]))


def clang_fields(record_name):
    roots = read_json_sequence(CLANG_AST / f"Client_{record_name}.jsonseq")
    record = next(
        node
        for root in roots
        for node, _ in walk(root)
        if node.get("kind") == "CXXRecordDecl"
        and node.get("name") == record_name
        and node.get("completeDefinition")
    )
    result = []
    for node, ancestors in walk(record):
        if node.get("kind") != "CXXOperatorCallExpr":
            continue
        args = node.get("inner", [])
        if len(args) < 3:
            continue
        key = first_string(args[2])
        if key is None:
            continue
        offset = args[2].get("range", {}).get("begin", {}).get("offset")
        if offset is None:
            offset = node.get("range", {}).get("begin", {}).get("offset", 0)
        result.append(
            {
                "key": key,
                "line": source_line(offset),
                "if_depth": sum(parent.get("kind") == "IfStmt" for parent in ancestors),
            }
        )
    return sorted(result, key=lambda x: (x["line"], x["key"]))


def callee(node):
    if not isinstance(node, dict):
        return None
    if node.get("kind") == "MemberExpr" and node.get("referencedMemberDecl"):
        return {"name": node.get("name"), "resolved": True}
    if node.get("kind") == "DeclRefExpr":
        ref = node.get("referencedDecl")
        if ref:
            return {"name": ref.get("name"), "resolved": True}
        return {"name": None, "resolved": False}
    for child in node.get("inner", []):
        result = callee(child)
        if result is not None:
            return result
    return None


ast_roots = []
for path in CLANG_AST.glob("Client_*.jsonseq"):
    ast_roots.extend(read_json_sequence(path))
clang_calls = {}
for root in ast_roots:
    for node, _ in walk(root):
        if node.get("kind") not in {"CallExpr", "CXXMemberCallExpr"}:
            continue
        children = node.get("inner", [])
        target = callee(children[0]) if children else None
        if target is None:
            continue
        line = ast_location_line(node)
        clang_calls.setdefault((line, target["name"]), target)


cpp_ls = json.loads(CPP_LS_DATA.read_text())
selected_calls = []
for row in cpp_ls["rows"]:
    if row["label"].startswith("registration.") or row["label"].endswith("_type"):
        continue
    clang_target = clang_calls.get((row["line"], row["token"]))
    selected_calls.append(
        {
            "label": row["label"],
            "line": row["line"],
            "name": row["token"],
            "cpp_ls_resolved": row["found_count"] > 0,
            "cpp_ls_target": (
                row["picked"].get("where") if row["picked"] is not None else None
            ),
            "clang_resolved": bool(clang_target and clang_target["resolved"]),
            "clang_target": clang_target["name"] if clang_target else None,
        }
    )

guard_data = json.loads(CPP_LS_GUARDS.read_text())
selected_guards = []
for row in guard_data["rows"]:
    matches = []
    for root in ast_roots:
        for node, _ in walk(root):
            name = node.get("name") or node.get("referencedDecl", {}).get("name")
            if name != row["token"] or node.get("kind") not in {
                "DeclRefExpr",
                "MemberExpr",
            }:
                continue
            loc = node.get("range", {}).get("begin", {})
            if "offset" not in loc or source_line(loc["offset"]) != row["line"]:
                continue
            resolved = bool(
                node.get("referencedDecl") or node.get("referencedMemberDecl")
            )
            matches.append({"kind": node["kind"], "resolved": resolved})
    selected_guards.append(
        {
            "label": row["label"],
            "line": row["line"],
            "name": row["token"],
            "cpp_ls_resolved": row["found_count"] > 0,
            "clang_reference_count": len(matches),
            "clang_resolved": bool(matches) and all(x["resolved"] for x in matches),
        }
    )

tree_sitter_specs = []
for needle, kind in [
    (b"bool Client::init_methods()", "function_definition"),
    (b"td::Status Client::process_get_me_query", "function_definition"),
    (b"td::Status Client::process_send_message_query", "function_definition"),
    (b"td::Status Client::process_get_updates_query", "function_definition"),
    (b"class Client::JsonUser", "class_specifier"),
    (b"class Client::JsonLivePhoto", "class_specifier"),
]:
    node = tree_node_at(needle, kind)
    tree_sitter_specs.append(
        {
            "source": needle.decode(),
            "node_type": kind,
            "has_error": node.has_error if node is not None else None,
        }
    )

serializers = {}
for name in ["JsonUser", "JsonLivePhoto"]:
    ts = tree_fields(name)
    clang = clang_fields(name)
    serializers[name] = {
        "tree_sitter_field_count": len(ts),
        "tree_sitter_fields": ts,
        "clang_field_count": len(clang),
        "clang_fields": clang,
        "field_keys_match": [x["key"] for x in ts] == [x["key"] for x in clang],
        "unconditional_fields": [x["key"] for x in clang if x["if_depth"] == 0],
        "conditional_fields": [x["key"] for x in clang if x["if_depth"] > 0],
    }

result = {
    "source": {
        "repo_commit": "5df614c91dab8662cfbb24a501ec89949fdcfebb",
        "client_cpp": str(CLIENT),
    },
    "tree_sitter_versions": {
        "tree_sitter": version("tree-sitter"),
        "tree_sitter_cpp": version("tree-sitter-cpp"),
    },
    "selected_tree_sitter_subtrees": tree_sitter_specs,
    "serializers": serializers,
    "selected_direct_calls": {
        "denominator": len(selected_calls),
        "cpp_ls_resolved": sum(x["cpp_ls_resolved"] for x in selected_calls),
        "clang_resolved": sum(x["clang_resolved"] for x in selected_calls),
        "rows": selected_calls,
    },
    "selected_guard_references": {
        "denominator": len(selected_guards),
        "cpp_ls_resolved": sum(x["cpp_ls_resolved"] for x in selected_guards),
        "clang_resolved": sum(x["clang_resolved"] for x in selected_guards),
        "rows": selected_guards,
    },
}
OUTPUT.write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps(result, indent=2))

#!/usr/bin/env python3
"""Verify the tracked P0-12 SDK witness comparison against ignored inputs.

The result records pins, archive and file hashes, line anchors, the 36-field
matrix and the three method returns. This checker has two independent layers:

* a tracked-matrix layer that works in a clean checkout: it binds the docs
  cells to the P0-11 fixture, checks the field/return matrices and recomputes
  every aggregate;
* an external-byte layer that runs only when the ignored documentation capture
  and extracted SDK trees are available: it recomputes hashes, checks every
  recorded line anchor and conservatively checks requiredness markers in the
  recorded declaration lines.

The checker does not re-interpret the SDKs and it does not promote any
observation to a Telegram contract fact. Requiredness remains a manual reading;
the declaration-marker check is a consistency guard, not a language parser.

Ignored inputs are optional unless --strict is given. Without --strict a clean
checkout reports missing ignored inputs as warnings and still checks the
tracked matrix. With --strict every ignored input is required.
"""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import re
import sys
from pathlib import Path

DEFAULT_RESULT = "research/results/sdk-witness-comparison-2026-12-04.json"
DEFAULT_DOCS = "target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body"
DEFAULT_CHANGELOG = "target/research/docs-capture-2026-12-02/core.telegram.org_bots_api-changelog.body"
DEFAULT_FIXTURE = "research/p0/semantics/specimens.json"

SDKS = ("aiogram", "python-telegram-bot", "grammy", "telegraf")
WITNESS_ROOT = "target/research/sdk-witnesses"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def read_lines(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8", errors="replace").splitlines()


def line_span(lines: list[str], line: int, line_end: int | None = None) -> str:
    if not 1 <= line <= len(lines):
        raise IndexError(f"line {line} is outside 1..{len(lines)}")
    if line_end is None:
        return lines[line - 1]
    if not line <= line_end <= len(lines):
        raise IndexError(f"line span {line}..{line_end} is outside 1..{len(lines)}")
    return " ".join(lines[line - 1 : line_end])


def declaration_requiredness(sdk: str, text: str) -> bool | None:
    """Return requiredness implied by a recorded declaration line.

    This is deliberately conservative and covers the markers used by the four
    pinned SDKs. It is not a parser for Python or TypeScript. ``None`` means
    the marker was not recognized and the manual requiredness stays unverified.
    """
    if not text.strip():
        return None
    if sdk in ("grammy", "telegraf"):
        return not ("?:" in text or "| undefined" in text)
    if sdk in ("aiogram", "python-telegram-bot"):
        optional_markers = ("| None", "= None", "Optional[", "= DEFAULT_NONE")
        return not any(marker in text for marker in optional_markers)
    return None


class Checker:
    def __init__(self, root: Path, strict: bool):
        self.root = root
        self.strict = strict
        self.checks = 0
        self.errors: list[str] = []
        self.warnings: list[str] = []

    def check(self, condition: bool, message: str) -> None:
        self.checks += 1
        if not condition:
            self.errors.append(message)

    def contains(self, text: str, token: str, label: str) -> None:
        # Docs/changelog checks may need to ignore markup and entity escapes;
        # SDK checks normally match raw source. Accept either exact or
        # tag-stripped, entity-unescaped, whitespace-collapsed containment.
        def plain(value: str) -> str:
            value = re.sub(r"<[^>]+>", " ", value)
            value = html.unescape(value)
            return " ".join(value.split())

        ok = token in text or plain(token) in plain(text)
        self.check(ok, f"{label}: missing {token!r}")

    def missing_input(self, message: str) -> None:
        if self.strict:
            self.errors.append(message)
        else:
            self.warnings.append(message)

    def input_file(self, relative: str, expected_sha: str, label: str) -> Path | None:
        path = self.root / relative
        if not path.is_file():
            self.missing_input(f"{label}: ignored input missing at {relative}")
            return None
        self.check(sha256(path) == expected_sha, f"{label}: SHA-256 mismatch")
        return path

    def witness_path(self, witness: dict, relative: str) -> Path:
        return self.root / WITNESS_ROOT / witness["extracted_dir"] / relative


def load_fixture(root: Path, relative: str, expected_sha: str) -> dict:
    path = root / relative
    if not path.is_file():
        raise FileNotFoundError(f"tracked fixture missing at {relative}")
    actual_sha = sha256(path)
    if actual_sha != expected_sha:
        raise ValueError(
            f"tracked fixture SHA-256 mismatch: expected {expected_sha}, got {actual_sha}"
        )
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise ValueError(f"tracked fixture is invalid JSON: {exc}") from exc


def fixture_return_type(return_entry: dict) -> str | None:
    """Render the fixture's small return-type vocabulary for matrix binding."""
    if return_entry.get("state") != "present":
        return None
    type_entry = return_entry.get("type", {})
    if type_entry.get("kind") == "reference":
        return type_entry.get("name")
    if type_entry.get("kind") == "array":
        item = type_entry.get("items", {})
        if item.get("kind") == "reference":
            return f"Array<{item['name']}>"
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=".", help="repository root")
    parser.add_argument("--result", default=DEFAULT_RESULT, help="tracked result JSON")
    parser.add_argument("--docs", default=DEFAULT_DOCS, help="captured Bot API HTML body")
    parser.add_argument("--changelog", default=DEFAULT_CHANGELOG, help="captured changelog body")
    parser.add_argument("--fixture", default=DEFAULT_FIXTURE, help="golden specimen fixture")
    parser.add_argument("--strict", action="store_true", help="fail when ignored inputs are missing")
    args = parser.parse_args()

    root = Path(args.root).resolve()
    result_path = root / args.result
    checker = Checker(root, args.strict)

    if not result_path.is_file():
        print(f"error: result not found: {result_path}", file=sys.stderr)
        return 2
    try:
        result = json.loads(result_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        print(f"error: invalid result JSON: {exc}", file=sys.stderr)
        return 2

    checker.check(result.get("format") == "tba-sdk-witness-comparison-v0",
                  "format: expected tba-sdk-witness-comparison-v0")
    checker.check(result.get("scope", {}).get("field_count") == 36, "scope: expected 36 fields")
    checker.check(result.get("scope", {}).get("return_count") == 3, "scope: expected 3 returns")

    try:
        fixture = load_fixture(
            root, args.fixture, result["inputs"]["fixture"]["sha256"]
        )
    except (FileNotFoundError, ValueError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    fixture_fields: dict[str, dict] = {}
    for specimen in fixture.get("specimens", []):
        for field in specimen.get("fields", []):
            fixture_fields[f"{specimen['name']}.{field['name']}"] = field

    # ------------------------------------------------------------------
    # Tracked-matrix layer: no ignored bytes are needed here.
    # ------------------------------------------------------------------
    field_matrix = result["field_matrix"]
    docs_fields = field_matrix["docs"]
    observed = field_matrix["observed"]
    absent = field_matrix["absent"]

    checker.check(len(fixture_fields) == 36, "fixture: expected 36 fields")
    checker.check(len(docs_fields) == 36, "field_matrix.docs: expected 36 paths")
    checker.check(set(docs_fields) == set(fixture_fields),
                  "field_matrix.docs: paths differ from the fixture")

    for path, docs_entry in docs_fields.items():
        fixture_entry = fixture_fields.get(path)
        if fixture_entry is None:
            continue
        checker.check(
            docs_entry["required"] == fixture_entry["required"],
            f"docs {path}: requiredness differs from fixture "
            f"({docs_entry['required']} vs {fixture_entry['required']})",
        )
        checker.check(
            docs_entry["line"] == fixture_entry["source_line"],
            f"docs {path}: source line differs from fixture "
            f"({docs_entry['line']} vs {fixture_entry['source_line']})",
        )
        checker.check(
            docs_entry["declared_type"] == fixture_entry["declared_type"],
            f"docs {path}: declared type differs from fixture",
        )

    present_counts: dict[str, int] = {}
    absent_counts: dict[str, int] = {}
    requiredness_matches: dict[str, int] = {}
    requiredness_mismatches: dict[str, list[str]] = {}

    for sdk in SDKS:
        observed_paths = set(observed.get(sdk, {}))
        absent_paths = set(absent.get(sdk, {}))
        checker.check(not (observed_paths & absent_paths),
                      f"{sdk}: path is both observed and absent")
        checker.check(observed_paths | absent_paths == set(docs_fields),
                      f"{sdk}: observed/absent paths do not cover the 36 docs fields")
        present_counts[sdk] = len(observed_paths)
        absent_counts[sdk] = len(absent_paths)
        checker.check(present_counts[sdk] + absent_counts[sdk] == 36,
                      f"{sdk}: present + absent != 36")

        matches: list[str] = []
        mismatches: list[str] = []
        for path, entry in observed.get(sdk, {}).items():
            docs_entry = docs_fields[path]
            (mismatches if entry["required"] != docs_entry["required"] else matches).append(path)
        requiredness_matches[sdk] = len(matches)
        requiredness_mismatches[sdk] = sorted(mismatches)

    for sdk, entry in absent.items():
        for path, detail in entry.items():
            checker.check(bool(detail.get("reason")), f"{sdk}.{path}: absent entry lacks reason")

    aggregates = result["aggregates"]
    checker.check(aggregates["field_pairs_total"] == 144, "aggregates: field_pairs_total")
    checker.check(aggregates["field_pairs_present"] == sum(present_counts.values()),
                  "aggregates: field_pairs_present mismatch")
    checker.check(aggregates["field_pairs_absent"] == sum(absent_counts.values()),
                  "aggregates: field_pairs_absent mismatch")
    checker.check(aggregates["requiredness_matches"] == sum(requiredness_matches.values()),
                  "aggregates: requiredness_matches mismatch")
    checker.check(aggregates["requiredness_mismatches"] ==
                  sum(len(v) for v in requiredness_mismatches.values()),
                  "aggregates: requiredness_mismatches mismatch")
    checker.check(sorted(aggregates["requiredness_mismatch_paths"]) ==
                  sorted({p for v in requiredness_mismatches.values() for p in v}),
                  "aggregates: requiredness_mismatch_paths mismatch")

    for sdk in SDKS:
        per_sdk = result["per_sdk"][sdk]
        checker.check(per_sdk["fields_present"] == present_counts[sdk],
                      f"per_sdk.{sdk}: fields_present mismatch")
        checker.check(per_sdk["fields_absent"] == absent_counts[sdk],
                      f"per_sdk.{sdk}: fields_absent mismatch")
        checker.check(per_sdk["requiredness_matches"] == requiredness_matches[sdk],
                      f"per_sdk.{sdk}: requiredness_matches mismatch")
        checker.check(per_sdk["requiredness_mismatches"] == requiredness_mismatches[sdk],
                      f"per_sdk.{sdk}: requiredness_mismatches mismatch")

    returns = result["return_matrix"]
    checker.check(len(returns["docs"]) == 3, "return_matrix.docs: expected 3 returns")
    fixture_specimens = {
        specimen["name"]: specimen for specimen in fixture.get("specimens", [])
    }
    for name, docs_entry in returns["docs"].items():
        specimen = fixture_specimens.get(name)
        if specimen is None:
            checker.check(False, f"return_matrix.docs: {name} missing from fixture")
            continue
        fixture_return = specimen.get("return")
        checker.check(isinstance(fixture_return, dict),
                      f"return_matrix.docs: {name} has no fixture return")
        if not isinstance(fixture_return, dict):
            continue
        checker.check(
            docs_entry["line"] == fixture_return.get("source_line"),
            f"docs return {name}: source line differs from fixture",
        )
        checker.check(
            docs_entry["type"] == fixture_return_type(fixture_return),
            f"docs return {name}: type differs from fixture",
        )

    checker.check(
        returns.get("classification_basis") == "manual_review",
        "return_matrix: SDK return classifications must be marked manual_review",
    )
    checker.check(
        bool(returns.get("classification_limitation")),
        "return_matrix: manual classification limitation must be stated",
    )

    return_classes: dict[str, int] = {}
    for name, docs_entry in returns["docs"].items():
        checker.check(name in returns["observed"].get("aiogram", {}),
                      f"return_matrix: {name} missing from observed matrix")
        for sdk in SDKS:
            entry = returns["observed"][sdk][name]
            checker.check(
                entry.get("classification_basis") == "manual_review",
                f"return_matrix.{name}.{sdk}: classification must be marked manual_review",
            )
            return_classes[entry["return_class"]] = return_classes.get(entry["return_class"], 0) + 1

    checker.check(len(return_classes) == 5, "return_matrix: expected five return classes")
    checker.check(return_classes.get("exact", 0) == 4, "return_matrix: expected 4 exact")
    checker.check(return_classes.get("array", 0) == 3, "return_matrix: expected 3 array")
    checker.check(return_classes.get("container", 0) == 1, "return_matrix: expected 1 container")
    checker.check(return_classes.get("narrowed", 0) == 2, "return_matrix: expected 2 narrowed")
    checker.check(return_classes.get("version_skew", 0) == 2, "return_matrix: expected 2 version skew")
    checker.check(returns.get("class_counts") == return_classes,
                  "return_matrix: recorded class_counts mismatch")
    checker.check(aggregates["return_target_compatible"] ==
                  return_classes.get("exact", 0) + return_classes.get("array", 0),
                  "aggregates: return_target_compatible mismatch")
    checker.check(aggregates["return_container"] == return_classes.get("container", 0),
                  "aggregates: return_container mismatch")
    checker.check(aggregates["return_narrowed"] == return_classes.get("narrowed", 0),
                  "aggregates: return_narrowed mismatch")
    checker.check(aggregates["return_version_skew"] == return_classes.get("version_skew", 0),
                  "aggregates: return_version_skew mismatch")

    # The tracked result deliberately retains no raw descriptions or full schemas.
    checker.check(len(result.get("discrepancies", [])) >= 10,
                  "discrepancies: expected the full observed class set")

    # ------------------------------------------------------------------
    # External-byte layer: only runs when ignored inputs are available.
    # ------------------------------------------------------------------
    docs_path = checker.input_file(args.docs, result["inputs"]["docs"]["sha256"], "docs")
    checker.input_file(args.changelog, result["inputs"]["changelog"]["sha256"], "changelog")

    witnesses = {w["id"]: w for w in result["sdk_witnesses"]}
    checker.check(len(witnesses) == 6, "sdk_witnesses: expected 6 pinned witnesses")
    witness_lines: dict[str, dict[str, list[str]]] = {}
    for witness_id, witness in witnesses.items():
        base = root / WITNESS_ROOT / witness["extracted_dir"]
        if not base.is_dir():
            checker.missing_input(f"{witness_id}: extracted tree missing at {base}")
            continue

        expected_files = witness.get("file_sha256", {})
        checker.check(set(expected_files) == set(witness.get("files", [])),
                      f"{witness_id}: file list and hash map differ")
        for relative, expected in expected_files.items():
            path = base / relative
            if not path.is_file():
                checker.check(False, f"{witness_id}: missing file {relative}")
                continue
            checker.check(sha256(path) == expected, f"{witness_id}: SHA-256 mismatch for {relative}")

        archive = root / WITNESS_ROOT / witness["pin"]["archive"]
        if archive.is_file():
            checker.check(sha256(archive) == witness["archive_sha256"],
                          f"{witness_id}: archive SHA-256 mismatch")
        else:
            checker.missing_input(f"{witness_id}: archive missing at {archive}")

        if witness.get("declared_bot_api"):
            anchor = witness["declared_bot_api_anchor"]
            path = base / anchor["file"]
            if path.is_file():
                lines = read_lines(path)
                checker.contains(line_span(lines, anchor["line"]), anchor["contains"],
                                 f"{witness_id}: declared Bot API anchor")

        witness_lines[witness_id] = {}

    def lines_for(witness_id: str, relative: str) -> list[str]:
        cache = witness_lines.setdefault(witness_id, {})
        if relative not in cache:
            cache[relative] = read_lines(checker.witness_path(witnesses[witness_id], relative))
        return cache[relative]

    docs_lines = read_lines(docs_path) if docs_path else None
    changelog_path = root / args.changelog
    changelog_lines = read_lines(changelog_path) if changelog_path.is_file() else None

    if docs_lines is not None:
        for path, docs_entry in docs_fields.items():
            field_name = path.split(".", 1)[1]
            checker.check(docs_entry["line"] <= len(docs_lines),
                          f"docs: line {docs_entry['line']} outside {path}")
            if docs_entry["line"] <= len(docs_lines):
                checker.contains(docs_lines[docs_entry["line"] - 1], field_name,
                                 f"docs: field anchor for {path}")

        for name, docs_entry in returns["docs"].items():
            checker.check(docs_entry["line"] <= len(docs_lines),
                          f"docs: return line outside range for {name}")
            if docs_entry["line"] <= len(docs_lines):
                checker.contains(docs_lines[docs_entry["line"] - 1], docs_entry["anchor"],
                                 f"docs: return anchor for {name}")

    for sdk in SDKS:
        for path, entry in observed.get(sdk, {}).items():
            witness_id = entry["witness"]
            if witness_id not in witnesses:
                checker.check(False, f"{path}: unknown witness {witness_id}")
                continue
            base = root / WITNESS_ROOT / witnesses[witness_id]["extracted_dir"]
            if not base.is_dir():
                continue
            source = base / entry["file"]
            if not source.is_file():
                checker.check(False, f"{path}: source file missing {entry['file']}")
                continue
            lines = lines_for(witness_id, entry["file"])
            text = line_span(lines, entry["line"], entry.get("line_end"))
            checker.contains(text, path.split(".", 1)[1], f"{path} [{sdk}]: field anchor")
            checker.contains(text, entry["type"], f"{path} [{sdk}]: type anchor")
            expected_required = declaration_requiredness(sdk, text)
            if expected_required is None:
                checker.warnings.append(
                    f"{path} [{sdk}]: requiredness marker not recognized; "
                    "manual requiredness remains unverified"
                )
            else:
                checker.check(
                    entry["required"] == expected_required,
                    f"{path} [{sdk}]: requiredness differs from declaration marker",
                )

    for name, docs_entry in returns["docs"].items():
        for sdk in SDKS:
            entry = returns["observed"][sdk][name]
            witness_id = entry["witness"]
            if witness_id not in witnesses:
                checker.check(False, f"{name} [{sdk}]: unknown witness {witness_id}")
                continue
            base = root / WITNESS_ROOT / witnesses[witness_id]["extracted_dir"]
            if not base.is_dir():
                continue
            source = base / entry["file"]
            if not source.is_file():
                checker.check(False, f"{name} [{sdk}]: source file missing {entry['file']}")
                continue
            lines = lines_for(witness_id, entry["file"])
            text = line_span(lines, entry["line"])
            checker.contains(text, entry["type"], f"{name} [{sdk}]: return type anchor")

    if changelog_lines is not None:
        for anchor in result["changelog_anchors"]:
            checker.check(1 <= anchor["line"] <= len(changelog_lines),
                          f"changelog: line {anchor['line']} outside range")
            if 1 <= anchor["line"] <= len(changelog_lines):
                checker.contains(changelog_lines[anchor["line"] - 1], anchor["contains"],
                                 f"changelog anchor line {anchor['line']}")

    for observation in result["adjacent_observations"]:
        for anchor in observation.get("anchors", []):
            if anchor.get("source") == "docs":
                if docs_lines is None:
                    continue
                if 1 <= anchor["line"] <= len(docs_lines):
                    checker.contains(docs_lines[anchor["line"] - 1], anchor["contains"],
                                     f"adjacent {observation['id']}: docs anchor")
                else:
                    checker.check(False, f"adjacent {observation['id']}: docs line out of range")
            elif "witness" in anchor:
                witness_id = anchor["witness"]
                if witness_id not in witnesses:
                    checker.check(False, f"adjacent {observation['id']}: unknown witness")
                    continue
                base = root / WITNESS_ROOT / witnesses[witness_id]["extracted_dir"]
                if not base.is_dir():
                    continue
                source = base / anchor["file"]
                if not source.is_file():
                    checker.check(False, f"adjacent {observation['id']}: missing {anchor['file']}")
                    continue
                lines = lines_for(witness_id, anchor["file"])
                text = line_span(lines, anchor["line"], anchor.get("line_end"))
                checker.contains(text, anchor["contains"],
                                 f"adjacent {observation['id']}: {witness_id} anchor")
            else:
                checker.check(False, f"adjacent {observation['id']}: unknown anchor source")

    print(f"checks: {checker.checks}")
    print(f"present fields: {present_counts}")
    print(f"absent fields: {absent_counts}")
    print(f"requiredness mismatches: {requiredness_mismatches}")
    print("SDK return classifications: manual_review (not semantically verified)")
    if checker.warnings:
        print("warnings:")
        for warning in checker.warnings:
            print(f"  - {warning}")
    if checker.errors:
        print("errors:")
        for error in checker.errors:
            print(f"  - {error}")
        return 1
    print("result: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

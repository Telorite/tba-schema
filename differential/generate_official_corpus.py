#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Generate the vendored official Draft 7 corpus from a pinned suite checkout.

The generator is intentionally explicit and offline after provisioning: it
reads a clean checkout of JSON-Schema-Test-Suite at EXPECTED_SUITE_COMMIT
under target/research/ (never fetched by CI) and writes
fixtures/official/draft7.json. Numeric tokens are preserved as raw strings,
duplicate JSON object keys are rejected, and every upstream group/test is
accounted as included or excluded with a reason. Official expected verdicts
are copied verbatim, never adjusted.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_SUITE = ROOT / "target/research/JSON-Schema-Test-Suite"
OUTPUT = ROOT / "fixtures/official/draft7.json"
EXPECTED_SUITE_COMMIT = "e2a68a15cd490750fd6b95e604e4054d7d978d1f"
SUITE_REPOSITORY = "https://github.com/json-schema-org/JSON-Schema-Test-Suite"


class Num(str):
    """Raw JSON number token preserved from the suite files."""


def _no_duplicates(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError(f"duplicate JSON object key: {key!r}")
        obj[key] = value
    return obj


def _reject_constant(token):
    raise ValueError(f"invalid JSON numeric constant: {token}")


def _load_raw(path):
    return json.loads(
        path.read_text(encoding="utf-8"),
        parse_int=Num,
        parse_float=Num,
        parse_constant=_reject_constant,
        object_pairs_hook=_no_duplicates,
    )


def _dumps_raw(value):
    """Serialize with Num tokens emitted unquoted and object order preserved."""
    if isinstance(value, Num):
        return str(value)
    if value is None:
        return "null"
    if value is True:
        return "true"
    if value is False:
        return "false"
    if isinstance(value, int):
        return str(value)
    if isinstance(value, float):
        return json.dumps(value)
    if isinstance(value, str):
        return json.dumps(value, ensure_ascii=False)
    if isinstance(value, list):
        return "[" + ",".join(_dumps_raw(item) for item in value) + "]"
    if isinstance(value, dict):
        return "{" + ",".join(
            json.dumps(key, ensure_ascii=False) + ":" + _dumps_raw(item)
            for key, item in value.items()
        ) + "}"
    raise TypeError(f"cannot serialize {type(value).__name__}")


def _verify_suite(suite):
    validation = suite / "validation"
    if not (validation / "check_validation_suite.py").is_file():
        raise SystemExit(f"not a JSON-Schema-Test-Suite checkout: {suite}")
    actual = subprocess.check_output(
        ["git", "-C", str(suite), "rev-parse", "HEAD"], text=True
    ).strip()
    if actual != EXPECTED_SUITE_COMMIT:
        raise SystemExit(f"suite commit {actual} != pinned {EXPECTED_SUITE_COMMIT}")
    status = subprocess.check_output(
        ["git", "-C", str(suite), "status", "--porcelain", "--untracked-files=all"],
        text=True,
    )
    if status:
        raise SystemExit(f"suite checkout is not clean: {suite}")
    return actual


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--suite-root", type=Path, default=DEFAULT_SUITE)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    suite = args.suite_root.resolve()
    commit = _verify_suite(suite)
    sys.path.insert(0, str(suite / "validation"))
    from check_validation_suite import collect, dialect_applies

    tests_root = suite / "validation" / "tests"
    groups = []
    source_hashes = {}
    excluded_groups = {
        "optional-subdirectory": 0,
        "proposal-subdirectory": 0,
        "incompatible-dialect": 0,
        "format-assertion-disabled": 0,
    }
    excluded_instances = dict.fromkeys(excluded_groups, 0)
    included_groups = included_instances = included_external_groups = 0
    total_groups = total_instances = 0
    for path in collect(tests_root):
        # collect() yields paths sorted by the suite checker.
        rel_to_suite = path.relative_to(suite).as_posix()
        rel_to_tests = path.relative_to(tests_root)
        source_hashes[rel_to_suite] = hashlib.sha256(path.read_bytes()).hexdigest()
        file_data = _load_raw(path)
        if not isinstance(file_data, dict) or not isinstance(file_data.get("tests"), list):
            raise SystemExit(f"{rel_to_suite}: expected object with tests array")
        for group_index, case in enumerate(file_data["tests"]):
            if not isinstance(case, dict) or "schema" not in case or "tests" not in case:
                raise SystemExit(f"{rel_to_suite}#{group_index}: malformed group")
            if "optional" in rel_to_tests.parts:
                reason = "optional-subdirectory"
            elif "proposals" in rel_to_tests.parts:
                reason = "proposal-subdirectory"
            elif not dialect_applies(case.get("compatibility"), 7):
                reason = "incompatible-dialect"
            elif "format-assertion" in case.get("tags", []):
                reason = "format-assertion-disabled"
            else:
                reason = None
            group_id = f"official-draft7:{rel_to_suite}#{group_index}"
            included = reason is None
            tests = []
            for test_index, test in enumerate(case["tests"]):
                if not isinstance(test, dict) or type(test.get("valid")) is not bool:
                    raise SystemExit(f"{group_id}:{test_index}: valid must be bool")
                tests.append({
                    "id": f"{group_id}:{test_index}",
                    "index": test_index,
                    "description": test.get("description"),
                    "expected": test["valid"],
                    "instance_json": _dumps_raw(test["data"]) if included else None,
                })
            external = case.get("externalSchemas", {})
            if included:
                included_groups += 1
                included_instances += len(tests)
                included_external_groups += bool(external)
                schema_json = _dumps_raw(case["schema"])
                external_json = {uri: _dumps_raw(sch) for uri, sch in external.items()}
            else:
                excluded_groups[reason] += 1
                excluded_instances[reason] += len(tests)
                schema_json = None
                external_json = {uri: None for uri in external}
            total_groups += 1
            total_instances += len(tests)
            groups.append({
                "id": group_id,
                "file": rel_to_suite,
                "group_index": group_index,
                "description": case.get("description"),
                "compatibility": case.get("compatibility"),
                "tags": case.get("tags", []),
                "status": "included" if included else "excluded",
                "exclusion_reason": reason,
                "schema_json": schema_json,
                "external_schemas": external_json,
                "tests": tests,
            })
    corpus = {
        "scope": "vendored official JSON Schema Test Suite, Draft 7 appliers only",
        "suite": {
            "repository": SUITE_REPOSITORY,
            "commit": commit,
            "license": "MIT",
            "license_file": "research/licenses/JSON-Schema-Test-Suite-MIT.txt",
            "license_sha256": hashlib.sha256((suite / "LICENSE").read_bytes()).hexdigest(),
            "source_file_sha256": source_hashes,
        },
        "summary": {
            "total_files": len(source_hashes),
            "total_groups": total_groups,
            "total_instances": total_instances,
            "included_groups": included_groups,
            "included_instances": included_instances,
            "included_external_groups": included_external_groups,
            "excluded_groups_by_reason": excluded_groups,
            "excluded_instances_by_reason": excluded_instances,
        },
        "groups": groups,
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(
        json.dumps(corpus, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(json.dumps(corpus["summary"], sort_keys=True))
    print(f"wrote {args.output} sha256={hashlib.sha256(args.output.read_bytes()).hexdigest()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

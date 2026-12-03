#!/usr/bin/env python3
"""Run pinned JSON Schema official validation tests on Draft 7 validators."""
import argparse
import hashlib
import importlib.metadata as metadata
import json
from pathlib import Path
import subprocess
import sys
from urllib.parse import urldefrag, urlsplit
import urllib.request

import fastjsonschema
from jsonschema import Draft7Validator
from referencing import Registry, Resource

ROOT = Path(__file__).resolve().parents[3]
EXPECTED_SUITE_COMMIT = "e2a68a15cd490750fd6b95e604e4054d7d978d1f"
DRAFT7 = "http://json-schema.org/draft-07/schema#"


def deny_urlopen(url, *args, **kwargs):
    raise RuntimeError(f"blocked unregistered network reference: {url}")


# fastjsonschema falls back to urllib for schemes without an explicit handler.
# Replace that fallback for this offline-only research runner.
urllib.request.urlopen = deny_urlopen


def verify_pinned_suite(suite):
    validation = suite / "validation"
    if not (validation / "check_validation_suite.py").is_file():
        raise ValueError(f"not a JSON-Schema-Test-Suite checkout: {suite}")
    actual_commit = subprocess.check_output(
        ["git", "-C", str(suite), "rev-parse", "HEAD"], text=True
    ).strip()
    if actual_commit != EXPECTED_SUITE_COMMIT:
        raise ValueError(
            f"suite commit {actual_commit} != pinned {EXPECTED_SUITE_COMMIT}"
        )
    status = subprocess.check_output(
        ["git", "-C", str(suite), "status", "--porcelain", "--untracked-files=all"],
        text=True,
    )
    if status:
        raise ValueError(f"suite checkout is not clean: {suite}")
    return actual_commit


def dialect_schema(schema):
    value = json.loads(json.dumps(schema))
    if isinstance(value, dict):
        value.setdefault("$schema", DRAFT7)
    return value


def external_map(case):
    result = {}
    for uri, schema in case.get("externalSchemas", {}).items():
        result[uri] = dialect_schema(schema)
    return result


def compiled_external_map(case):
    """Build only an offline URI lookup for resources already in the suite case."""
    resources = external_map(case)

    def index_absolute_ids(value):
        if isinstance(value, dict):
            identifier = value.get("$id")
            if isinstance(identifier, str):
                uri, _fragment = urldefrag(identifier)
                if urlsplit(uri).scheme:
                    resource = dialect_schema(value)
                    previous = resources.get(uri)
                    if previous is not None and previous != resource:
                        raise ValueError(f"conflicting suite resources for URI: {uri}")
                    resources[uri] = resource
            for child in value.values():
                index_absolute_ids(child)
        elif isinstance(value, list):
            for child in value:
                index_absolute_ids(child)

    for schema in tuple(resources.values()):
        index_absolute_ids(schema)
    return resources


def py_reference(case):
    external = external_map(case)
    registry = Registry().with_resources(
        (uri, Resource.from_contents(schema)) for uri, schema in external.items()
    )
    validator = Draft7Validator(case["schema"], registry=registry)
    return [validator.is_valid(test["data"]) for test in case["tests"]]


def py_compiled(case):
    external = compiled_external_map(case)

    def no_network(uri):
        if uri not in external:
            raise RuntimeError(f"blocked unregistered external reference: {uri}")
        return external[uri]

    schemes = {"http", "https", "ftp", "file", "urn", "ws", "wss"}
    handlers = {scheme: no_network for scheme in schemes}
    schema = dialect_schema(case["schema"])
    validate = fastjsonschema.compile(
        schema, handlers=handlers, use_default=False, use_formats=False
    )
    values = []
    for test in case["tests"]:
        try:
            validate(test["data"])
            values.append(True)
        except fastjsonschema.JsonSchemaValueException:
            values.append(False)
    return values


def rust(case, rust_bin):
    request = {
        "schema": dialect_schema(case["schema"]),
        "externalSchemas": external_map(case),
        "tests": case["tests"],
    }
    result = subprocess.run(
        [str(rust_bin)], input=json.dumps(request, separators=(",", ":")) + "\n",
        text=True, capture_output=True, timeout=20, check=True,
    )
    output = json.loads(result.stdout)
    if "error" in output:
        raise RuntimeError(output["error"])
    values = output.get("results")
    if not isinstance(values, list) or any(type(value) is not bool for value in values):
        raise ValueError("Rust lane returned malformed results")
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--suite-root",
        type=Path,
        default=ROOT / "target/research/JSON-Schema-Test-Suite",
        help="external clean checkout at the pinned suite commit (not vendored)",
    )
    parser.add_argument(
        "--rust-bin",
        type=Path,
        default=ROOT / "target/debug/examples/_p0_official_suite_oracle",
    )
    parser.add_argument(
        "--report",
        type=Path,
        default=ROOT / "target/research/official-json-schema-draft7-report-rerun.json",
        help="write a new run report here; never overwrite the tracked baseline",
    )
    args = parser.parse_args()
    suite = args.suite_root.resolve()
    validation = suite / "validation"
    try:
        actual_commit = verify_pinned_suite(suite)
    except (ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    rust_bin = args.rust_bin.resolve()
    if not rust_bin.is_file():
        parser.error(f"Rust oracle binary not found: {rust_bin}")
    sys.path.insert(0, str(validation))
    from check_validation_suite import collect, dialect_applies, load

    cases = []
    skipped = {"optional-subdirectory": 0, "proposal-subdirectory": 0,
               "incompatible-dialect": 0, "format-assertion-disabled": 0}
    root = validation / "tests"
    for path in collect(root):
        relative = path.relative_to(root)
        if "optional" in relative.parts:
            skipped["optional-subdirectory"] += 1
            continue
        if "proposals" in relative.parts:
            skipped["proposal-subdirectory"] += 1
            continue
        file_data = load(path)
        for case in file_data["tests"]:
            if not dialect_applies(case.get("compatibility"), 7):
                skipped["incompatible-dialect"] += 1
                continue
            if "format-assertion" in case.get("tags", []):
                skipped["format-assertion-disabled"] += 1
                continue
            cases.append((path.relative_to(suite).as_posix(), case))

    report = {
        "scope": "official JSON Schema Validation Test Suite; Draft 7; required non-format-assertion cases",
        "suite_commit": actual_commit,
        "suite_commit_date": subprocess.check_output(
            ["git", "-C", str(suite), "show", "-s", "--format=%cs", "HEAD"], text=True
        ).strip(),
        "suite_license_sha256": hashlib.sha256((suite / "LICENSE").read_bytes()).hexdigest(),
        "python": sys.version.split()[0],
        "packages": {name: metadata.version(name) for name in (
            "jsonschema", "fastjsonschema", "attrs", "referencing", "rpds-py",
            "jsonschema-specifications"
        )},
        "skipped": skipped,
        "cases": [],
    }
    counts = {name: {"ran": 0, "errors": 0, "mismatches": 0}
              for name in ("python-jsonschema", "fastjsonschema", "rust-jsonschema")}
    pairwise = 0
    for path, case in cases:
        row = {"file": path, "case": case["description"], "tests": []}
        outputs = {}
        for name, lane in (("python-jsonschema", py_reference),
                           ("fastjsonschema", py_compiled),
                           ("rust-jsonschema", lambda item: rust(item, rust_bin))):
            try:
                values = lane(case)
                if len(values) != len(case["tests"]):
                    raise ValueError("validator returned wrong result count")
                outputs[name] = values
                counts[name]["ran"] += len(values)
            except Exception as error:  # evidence: retain failures, never accept or drop
                outputs[name] = None
                counts[name]["errors"] += len(case["tests"])
                row.setdefault("errors", {})[name] = {
                    "type": type(error).__name__, "detail": str(error)[:1000]
                }
        for index, test in enumerate(case["tests"]):
            result = {"description": test["description"], "expected": test["valid"], "results": {}}
            actual = []
            for name, values in outputs.items():
                value = None if values is None else values[index]
                result["results"][name] = value
                if value is not None:
                    actual.append(value)
                    if value != test["valid"]:
                        counts[name]["mismatches"] += 1
            result["pairwise_disagreement"] = len(set(actual)) > 1
            pairwise += int(result["pairwise_disagreement"])
            row["tests"].append(result)
        if any(row.get("errors", {}).values()) or any(t["pairwise_disagreement"] for t in row["tests"]):
            report["cases"].append(row)
    report["summary"] = {
        "included_groups": len(cases),
        "included_test_instances": sum(len(case["tests"]) for _, case in cases),
        "engines": counts,
        "groups_with_externalSchemas": sum(bool(case.get("externalSchemas")) for _, case in cases),
        "pairwise_disagreement_test_instances": pairwise,
        "mismatch_groups_retained": len(report["cases"]),
    }
    out = args.report
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps({"summary": report["summary"], "skipped": skipped}, sort_keys=True))
    print(f"report={out} sha256={hashlib.sha256(out.read_bytes()).hexdigest()}")
    return 0 if all(value["errors"] == 0 and value["mismatches"] == 0
                    for value in counts.values()) and pairwise == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())

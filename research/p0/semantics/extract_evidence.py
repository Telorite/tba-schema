#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Build provisional evidence records for five pinned Bot API documentation specimens.

This is research tooling, not a production adapter. It reads the already-generated
tba-parser and GramIO projections, checks them against a manually authored golden
fixture for the captured HTML, and emits a deterministic record with explicit
present/unknown/unsupported/error states. It never treats parser agreement as a
Telegram contract and never fills an unknown with an absence.
"""

import argparse
import hashlib
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "research" / "p0" / "docs"))
import compare_outputs as comparator  # noqa: E402

EXPECTED_HTML_SHA256 = "71dc0ac3f493a0b136eea1e836784ed755f73bff7ac2ddee04e5ffffa6c399e1"
EXPECTED_TBA_SHA256 = "edb6fa2edd63125b74c8f66125a5af0073507723ad78af0dac5cb69055732127"
EXPECTED_GRAMIO_SHA256 = "ae794b60cd839172bf35b4625cfd1332ef774b9a55b3b5180d5797fb15ee6331"
EXPECTED_SPECIMENS = ("getUpdates", "User", "getMe", "sendMessage", "LivePhoto")
STATES = ("present", "unknown", "unsupported", "error")
DECISION_REFS = ("B012", "B013")
DECISION_SCOPE = "representation policy only; not a Telegram contract, parser selection or P1 approval"


class InputError(RuntimeError):
    """Raised when a pinned input or golden fixture is not the expected one."""


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_path(path):
    return sha256_bytes(Path(path).read_bytes())


def load_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def write_json(path, value):
    data = json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n"
    Path(path).write_text(data, encoding="utf-8")
    return sha256_bytes(data.encode("utf-8"))


def require_hash(path, expected, label, allow_different):
    actual = sha256_path(path)
    if actual != expected and not allow_different:
        raise InputError(
            f"{label} hash mismatch: {actual} != {expected}; "
            "pass --allow-different-inputs only for an explicitly recorded research replay"
        )
    return actual


def line_list(html_path):
    return Path(html_path).read_text(encoding="utf-8").splitlines()


def _line_contains(lines, line_number, needle):
    if not isinstance(line_number, int) or line_number < 1 or line_number > len(lines):
        return False
    return needle in lines[line_number - 1]


def _next_h4_line(lines, start_line):
    for index in range(start_line, len(lines)):
        if "<h4>" in lines[index]:
            return index + 1
    return len(lines) + 1


def verify_source_lines(golden, html_path):
    """Check the fixture's line anchors without parsing HTML structure."""
    lines = line_list(html_path)
    specimens = golden["specimens"]
    names = [specimen["name"] for specimen in specimens]
    if tuple(names) != EXPECTED_SPECIMENS:
        raise InputError(f"golden specimen order/set mismatch: {names}")
    seen = set()
    for specimen in specimens:
        name = specimen["name"]
        if name in seen:
            raise InputError(f"duplicate specimen in golden: {name}")
        seen.add(name)
        anchor = specimen["anchor"].lstrip("#")
        anchor_line = specimen["source_line"]
        if not _line_contains(lines, anchor_line, f'name="{anchor}"'):
            raise InputError(f"source anchor line mismatch for {name}: {anchor_line}")
        section_end = _next_h4_line(lines, anchor_line)
        if specimen.get("description_line") is not None:
            if not _line_contains(lines, specimen["description_line"], "<p>"):
                raise InputError(
                    f"description line does not contain a paragraph for {name}: "
                    f"{specimen['description_line']}"
                )
        for field in specimen["fields"]:
            if not _line_contains(lines, field["source_line"], f"<td>{field['name']}</td>"):
                raise InputError(
                    f"field source line mismatch for {name}.{field['name']}: "
                    f"{field['source_line']}"
                )
            if not (anchor_line < field["source_line"] < section_end):
                raise InputError(
                    f"field source line outside section for {name}.{field['name']}: "
                    f"{field['source_line']} not in ({anchor_line}, {section_end})"
                )
        return_note = specimen.get("return")
        if return_note is not None:
            line = return_note.get("source_line")
            if not isinstance(line, int) or line < 1 or line > len(lines):
                raise InputError(f"return source line out of range for {name}: {line}")
    return {"verified": True, "html_sha256": sha256_path(html_path)}


def _index_unique(rows, key, label):
    result = {}
    for row in rows:
        name = row.get(key)
        if name is None:
            raise InputError(f"{label} row without {key}: {row!r}")
        if name in result:
            raise InputError(f"duplicate {label} name: {name}")
        result[name] = row
    return result


def tba_method_fields(method):
    return comparator.field_rows(method, "tba", "methods")


def gramio_method_fields(method):
    return comparator.field_rows(method, "gram", "methods")


def tba_object_fields(obj):
    return comparator.field_rows(obj, "tba", "objects")


def gramio_object_fields(obj):
    return comparator.field_rows(obj, "gram", "objects")


def field_name(field, side):
    return comparator.field_name(field, side)


def field_shape(field, side):
    return comparator.type_shape(field["type"] if side == "tba" else field, side)


def field_annotations(field, side):
    return comparator.annotations(field["type"] if side == "tba" else field, side)


def compare_value(expected, observed):
    if expected == observed:
        return "agree"
    return "disagree"


def annotated_observation(annotations, key, side):
    if side == "tba":
        return annotations.get(key)
    return annotations.get(key)


def annotation_role(annotations, key):
    if annotations.get(key) is True:
        return key
    return None


def _facet_record(state, value=None, expected=None, tba=None, gramio=None,
                  comparison="not_comparable", basis="docs_table", **extra):
    record = {
        "state": state,
        "basis": basis,
        "comparison": comparison,
    }
    if value is not None or state in ("present", "unsupported"):
        record["value"] = value
    if expected is not None:
        record["expected"] = expected
    if tba is not None:
        record["tba"] = tba
    if gramio is not None:
        record["gramio"] = gramio
    record.update(extra)
    return record


def _diagnostic(code, path, detail, **fields):
    result = {
        "code": code,
        "path": path,
        "detail": detail,
    }
    result.update(fields)
    return result


def compare_field(specimen_name, golden_field, tba_field, gramio_field):
    path = f"{specimen_name}.{golden_field['name']}"
    diagnostics = []
    observed = {
        "tba": {
            "name": field_name(tba_field, "tba"),
            "required": tba_field.get("required"),
            "type": field_shape(tba_field, "tba"),
            "annotations": field_annotations(tba_field, "tba"),
        },
        "gramio": {
            "name": field_name(gramio_field, "gram"),
            "required": gramio_field.get("required"),
            "type": field_shape(gramio_field, "gram"),
            "annotations": field_annotations(gramio_field, "gram"),
        },
    }
    tba_ann = observed["tba"]["annotations"]
    gram_ann = observed["gramio"]["annotations"]
    facets = {}

    expected_required = golden_field["required"]
    tba_required = observed["tba"]["required"]
    gram_required = observed["gramio"]["required"]
    required_comparison = compare_value(expected_required, tba_required)
    if required_comparison == "agree":
        required_comparison = compare_value(expected_required, gram_required)
    if required_comparison != "agree":
        diagnostics.append(
            _diagnostic(
                "requiredness_mismatch",
                path,
                "expected requiredness does not match one or both projections",
                expected=expected_required,
                tba=tba_required,
                gramio=gram_required,
            )
        )
    facets["required"] = _facet_record(
        "present",
        value=expected_required,
        expected=expected_required,
        tba=tba_required,
        gramio=gram_required,
        comparison=required_comparison,
        basis=golden_field.get("required_basis"),
    )

    expected_type = golden_field["facets"]["type"]
    type_comparison = compare_value(expected_type, observed["tba"]["type"])
    if type_comparison == "agree":
        type_comparison = compare_value(expected_type, observed["gramio"]["type"])
    if type_comparison != "agree":
        diagnostics.append(
            _diagnostic(
                "type_shape_mismatch",
                path,
                "expected type shape does not match one or both projections",
                expected=expected_type,
                tba=observed["tba"]["type"],
                gramio=observed["gramio"]["type"],
            )
        )
    facets["type"] = _facet_record(
        "present",
        value=expected_type,
        expected=expected_type,
        tba=observed["tba"]["type"],
        gramio=observed["gramio"]["type"],
        comparison=type_comparison,
    )

    if "default" in golden_field["facets"]:
        expected_default = golden_field["facets"]["default"]
        tba_default = tba_ann.get("default")
        gram_default = gram_ann.get("default")
        comparison = compare_value(expected_default, tba_default)
        if comparison == "agree":
            comparison = compare_value(expected_default, gram_default)
        if comparison != "agree":
            diagnostics.append(
                _diagnostic(
                    "default_value_mismatch",
                    path,
                    "expected default does not match one or both projections",
                    expected=expected_default,
                    tba=tba_default,
                    gramio=gram_default,
                )
            )
        facets["default"] = _facet_record(
            "present",
            value=expected_default,
            expected=expected_default,
            tba=tba_default,
            gramio=gram_default,
            comparison=comparison,
        )

    if "range" in golden_field["facets"]:
        expected_range = golden_field["facets"]["range"]
        tba_range = {"min": tba_ann.get("min"), "max": tba_ann.get("max")}
        gram_range = {"min": gram_ann.get("min"), "max": gram_ann.get("max")}
        comparison = compare_value(expected_range, tba_range)
        if comparison == "agree":
            comparison = compare_value(expected_range, gram_range)
        if comparison != "agree":
            diagnostics.append(
                _diagnostic(
                    "range_value_mismatch",
                    path,
                    "expected range does not match one or both projections",
                    expected=expected_range,
                    tba=tba_range,
                    gramio=gram_range,
                )
            )
        facets["range"] = _facet_record(
            "present",
            value=expected_range,
            expected=expected_range,
            tba=tba_range,
            gramio=gram_range,
            comparison=comparison,
        )

    if "length" in golden_field["facets"]:
        expected_length = golden_field["facets"]["length"]
        tba_length = {
            "min": tba_ann.get("minLen"),
            "max": tba_ann.get("maxLen"),
        }
        gram_length = {
            "min": gram_ann.get("minLen"),
            "max": gram_ann.get("maxLen"),
        }
        comparison = compare_value(expected_length, tba_length)
        if comparison == "agree":
            comparison = compare_value(expected_length, gram_length)
        if comparison != "agree":
            diagnostics.append(
                _diagnostic(
                    "length_value_mismatch",
                    path,
                    "expected length constraint does not match one or both projections",
                    expected=expected_length,
                    tba=tba_length,
                    gramio=gram_length,
                )
            )
        facets["length"] = _facet_record(
            "present",
            value=expected_length,
            expected=expected_length,
            tba=tba_length,
            gramio=gram_length,
            comparison=comparison,
        )

    if golden_field["facets"].get("literal_true") is True:
        tba_role = annotation_role(tba_ann, "default") or annotation_role(tba_ann, "const")
        gram_role = annotation_role(gram_ann, "const") or annotation_role(gram_ann, "default")
        tba_value = tba_ann.get(tba_role) if tba_role else None
        gram_value = gram_ann.get(gram_role) if gram_role else None
        role_comparison = "agree"
        if tba_role != "const" or gram_role != "const":
            role_comparison = "role_conflict"
            diagnostics.append(
                _diagnostic(
                    "literal_true_projected_as_default",
                    path,
                    "the captured Type cell is literal True; a default annotation is not the same role, even when the value is true",
                    tba={"role": tba_role, "value": tba_value},
                    gramio={"role": gram_role, "value": gram_value},
                )
            )
        if tba_value is not True or gram_value is not True:
            role_comparison = "disagree"
            diagnostics.append(
                _diagnostic(
                    "literal_true_value_mismatch",
                    path,
                    "literal True is not preserved as true by both projections",
                    tba={"role": tba_role, "value": tba_value},
                    gramio={"role": gram_role, "value": gram_value},
                )
            )
        facets["literal_true"] = _facet_record(
            "present",
            value=True,
            expected=True,
            tba={"role": tba_role, "value": tba_value},
            gramio={"role": gram_role, "value": gram_value},
            comparison=role_comparison,
        )

    for prose_key, detail in (
        ("condition", "conditional presence is expressed only in prose and is not structured by either projection"),
        ("prose_constraint", "the prose constraint is not represented as a machine-readable range by either projection"),
    ):
        prose = golden_field["facets"].get(prose_key)
        if prose is not None:
            diagnostics.append(
                _diagnostic(
                    "conditional_required_prose_unsupported"
                    if prose_key == "condition"
                    else "prose_constraint_not_machine_readable",
                    path,
                    detail,
                    value=prose["value"],
                    tba=None,
                    gramio=None,
                )
            )
            facets[prose_key] = _facet_record(
                prose["state"],
                value=prose["value"],
                tba=None,
                gramio=None,
                comparison="not_comparable",
                basis=prose["basis"],
            )

    for marker in ("semanticType",):
        for side, annotations in (("tba", tba_ann), ("gramio", gram_ann)):
            for key, value in annotations.items():
                if key.endswith("." + marker) or key == marker:
                    diagnostics.append(
                        _diagnostic(
                            "one_sided_semantic_marker",
                            f"{path}.{key}",
                            "semantic marker exists on one projection only; it is not accepted as a Telegram fact",
                            side=side,
                            marker=marker,
                            value=value,
                        )
                    )
                    facets.setdefault(
                        "semantic_markers",
                        _facet_record(
                            "unsupported",
                            value={},
                            comparison="not_comparable",
                            basis="projection_marker",
                        ),
                    )
                    facets["semantic_markers"]["value"][side] = {
                        key: value
                    }

    diagnostics.sort(key=lambda item: (item["path"], item["code"], item["detail"]))
    return {
        "name": golden_field["name"],
        "source": {
            "line": golden_field["source_line"],
            "declared_type": golden_field["declared_type"],
        },
        "expected": {
            "required": expected_required,
            "facets": golden_field["facets"],
        },
        "observed": observed,
        "facets": facets,
        "diagnostics": diagnostics,
    }


def compare_return(specimen_name, golden_return, tba_return, gramio_return):
    path = f"{specimen_name}.return"
    expected = golden_return["type"]
    tba_shape = comparator.type_shape(tba_return, "tba")
    gram_shape = comparator.type_shape(gramio_return, "gram")
    comparison = compare_value(expected, tba_shape)
    if comparison == "agree":
        comparison = compare_value(expected, gram_shape)
    diagnostics = []
    if comparison != "agree":
        diagnostics.append(
            _diagnostic(
                "return_type_mismatch",
                path,
                "expected return type does not match one or both projections",
                expected=expected,
                tba=tba_shape,
                gramio=gram_shape,
            )
        )
    return {
        "state": "present",
        "value": expected,
        "expected": expected,
        "tba": tba_shape,
        "gramio": gram_shape,
        "comparison": comparison,
        "source_line": golden_return["source_line"],
        "diagnostics": diagnostics,
    }


def build_record(specimen, tba_projection, gramio_projection):
    name = specimen["name"]
    kind = specimen["kind"]
    diagnostics = []
    if kind == "method":
        tba_rows = _index_unique(tba_projection["methods"], "name", "tba method")
        gram_rows = _index_unique(gramio_projection["methods"], "name", "gramio method")
        tba_subject = tba_rows.get(name)
        gram_subject = gram_rows.get(name)
        if tba_subject is None or gram_subject is None:
            missing = [side for side, value in (("tba", tba_subject), ("gramio", gram_subject)) if value is None]
            diagnostics.append(
                _diagnostic(
                    "specimen_missing_in_projection",
                    name,
                    "specimen is absent from at least one projection",
                    missing=missing,
                )
            )
            return {
                "name": name,
                "kind": kind,
                "state": "error",
                "diagnostics": diagnostics,
            }
        tba_fields = tba_method_fields(tba_subject)
        gram_fields = gramio_method_fields(gram_subject)
        tba_names = [field_name(field, "tba") for field in tba_fields]
        gram_names = [field_name(field, "gram") for field in gram_fields]
        golden_names = [field["name"] for field in specimen["fields"]]
        if tba_names != golden_names or gram_names != golden_names:
            diagnostics.append(
                _diagnostic(
                    "field_set_mismatch",
                    name,
                    "projection field set/order differs from the golden fixture",
                    expected=golden_names,
                    tba=tba_names,
                    gramio=gram_names,
                )
            )
        tba_by_name = {field_name(field, "tba"): field for field in tba_fields}
        gram_by_name = {field_name(field, "gram"): field for field in gram_fields}
        fields = []
        for golden_field in specimen["fields"]:
            path = f"{name}.{golden_field['name']}"
            if golden_field["name"] not in tba_by_name or golden_field["name"] not in gram_by_name:
                diagnostics.append(
                    _diagnostic(
                        "field_missing_in_projection",
                        path,
                        "field is absent from at least one projection",
                        tba=golden_field["name"] in tba_by_name,
                        gramio=golden_field["name"] in gram_by_name,
                    )
                )
                fields.append(
                    {
                        "name": golden_field["name"],
                        "state": "error",
                        "diagnostics": [
                            _diagnostic(
                                "field_missing_in_projection",
                                path,
                                "field is absent from at least one projection",
                            )
                        ],
                    }
                )
                continue
            field_record = compare_field(
                name,
                golden_field,
                tba_by_name[golden_field["name"]],
                gram_by_name[golden_field["name"]],
            )
            fields.append(field_record)
        record = {
            "name": name,
            "kind": kind,
            "source": {
                "anchor": specimen["anchor"],
                "line": specimen["source_line"],
                "description_line": specimen["description_line"],
            },
            "state": "present" if not any(f.get("state") == "error" for f in fields) else "error",
            "fields": fields,
            "diagnostics": diagnostics,
        }
        if "return" in specimen:
            record["return"] = compare_return(
                name,
                specimen["return"],
                tba_subject["return_type"],
                gram_subject["returns"],
            )
            diagnostics.extend(record["return"]["diagnostics"])
        if "multipart" in specimen:
            tba_multipart = tba_subject.get("hasMultipart")
            gram_multipart = gram_subject.get("hasMultipart")
            comparison = compare_value(specimen["multipart"], tba_multipart)
            if comparison == "agree":
                comparison = compare_value(specimen["multipart"], gram_multipart)
            if comparison != "agree":
                diagnostics.append(
                    _diagnostic(
                        "multipart_mismatch",
                        f"{name}.multipart",
                        "multipart classification does not match the golden fixture",
                        expected=specimen["multipart"],
                        tba=tba_multipart,
                        gramio=gram_multipart,
                    )
                )
            record["multipart"] = _facet_record(
                "present",
                value=specimen["multipart"],
                expected=specimen["multipart"],
                tba=tba_multipart,
                gramio=gram_multipart,
                comparison=comparison,
                basis="derived_no_file_parameters",
            )
        if "parameters" in specimen:
            params = specimen["parameters"]
            tba_count = len(tba_fields)
            gram_count = len(gram_fields)
            comparison = "agree" if tba_count == 0 and gram_count == 0 else "disagree"
            if comparison != "agree":
                diagnostics.append(
                    _diagnostic(
                        "explicit_no_parameters_not_observed",
                        f"{name}.parameters",
                        "the docs explicitly say there are no parameters, but a projection contains fields",
                        tba=tba_count,
                        gramio=gram_count,
                    )
                )
            record["parameters"] = {
                "state": params["state"],
                "value": params["value"],
                "explicit_absence": params["explicit_absence"],
                "basis": params["basis"],
                "source_line": params["source_line"],
                "tba_count": tba_count,
                "gramio_count": gram_count,
                "comparison": comparison,
            }
    elif kind == "object":
        tba_rows = _index_unique(tba_projection["objects"], "name", "tba object")
        gram_rows = _index_unique(gramio_projection["objects"], "name", "gramio object")
        tba_subject = tba_rows.get(name)
        gram_subject = gram_rows.get(name)
        if tba_subject is None or gram_subject is None:
            missing = [side for side, value in (("tba", tba_subject), ("gramio", gram_subject)) if value is None]
            diagnostics.append(
                _diagnostic(
                    "specimen_missing_in_projection",
                    name,
                    "specimen is absent from at least one projection",
                    missing=missing,
                )
            )
            return {
                "name": name,
                "kind": kind,
                "state": "error",
                "diagnostics": diagnostics,
            }
        tba_fields = tba_object_fields(tba_subject)
        gram_fields = gramio_object_fields(gram_subject)
        tba_names = [field_name(field, "tba") for field in tba_fields]
        gram_names = [field_name(field, "gram") for field in gram_fields]
        golden_names = [field["name"] for field in specimen["fields"]]
        if tba_names != golden_names or gram_names != golden_names:
            diagnostics.append(
                _diagnostic(
                    "field_set_mismatch",
                    name,
                    "projection field set/order differs from the golden fixture",
                    expected=golden_names,
                    tba=tba_names,
                    gramio=gram_names,
                )
            )
        tba_by_name = {field_name(field, "tba"): field for field in tba_fields}
        gram_by_name = {field_name(field, "gram"): field for field in gram_fields}
        fields = []
        for golden_field in specimen["fields"]:
            path = f"{name}.{golden_field['name']}"
            if golden_field["name"] not in tba_by_name or golden_field["name"] not in gram_by_name:
                diagnostics.append(
                    _diagnostic(
                        "field_missing_in_projection",
                        path,
                        "field is absent from at least one projection",
                        tba=golden_field["name"] in tba_by_name,
                        gramio=golden_field["name"] in gram_by_name,
                    )
                )
                fields.append(
                    {
                        "name": golden_field["name"],
                        "state": "error",
                        "diagnostics": [
                            _diagnostic(
                                "field_missing_in_projection",
                                path,
                                "field is absent from at least one projection",
                            )
                        ],
                    }
                )
                continue
            field_record = compare_field(
                name,
                golden_field,
                tba_by_name[golden_field["name"]],
                gram_by_name[golden_field["name"]],
            )
            fields.append(field_record)
        record = {
            "name": name,
            "kind": kind,
            "source": {
                "anchor": specimen["anchor"],
                "line": specimen["source_line"],
                "description_line": specimen["description_line"],
            },
            "state": "present" if not any(f.get("state") == "error" for f in fields) else "error",
            "fields": fields,
            "diagnostics": diagnostics,
        }
    else:
        raise InputError(f"unsupported specimen kind: {kind}")

    record["diagnostics"] = sorted(
        diagnostics, key=lambda item: (item["path"], item["code"], item["detail"])
    )
    return record


def summarize(records):
    fields = [field for record in records for field in record.get("fields", [])]
    facet_states = {state: 0 for state in STATES}
    comparisons = {"agree": 0, "disagree": 0, "not_comparable": 0, "role_conflict": 0}
    diagnostics = []
    for record in records:
        diagnostics.extend(record.get("diagnostics", []))
        for field in record.get("fields", []):
            diagnostics.extend(field.get("diagnostics", []))
            for facet in field.get("facets", {}).values():
                state = facet.get("state", "unknown")
                facet_states[state] = facet_states.get(state, 0) + 1
                comparison = facet.get("comparison", "not_comparable")
                comparisons[comparison] = comparisons.get(comparison, 0) + 1
        for key in ("return", "multipart", "parameters"):
            if key in record:
                value = record[key]
                state = value.get("state", "unknown")
                facet_states[state] = facet_states.get(state, 0) + 1
                comparison = value.get("comparison", "not_comparable")
                comparisons[comparison] = comparisons.get(comparison, 0) + 1
    by_code = {}
    for diagnostic in diagnostics:
        by_code[diagnostic["code"]] = by_code.get(diagnostic["code"], 0) + 1
    return {
        "specimens": len(records),
        "methods": sum(1 for record in records if record["kind"] == "method"),
        "objects": sum(1 for record in records if record["kind"] == "object"),
        "fields": len(fields),
        "returns": sum(1 for record in records if "return" in record),
        "facet_states": facet_states,
        "comparisons": comparisons,
        "diagnostics": len(diagnostics),
        "diagnostics_by_code": dict(sorted(by_code.items())),
    }


def build_document(golden, tba_projection, gramio_projection, source_verification, input_hashes):
    records = [
        build_record(specimen, tba_projection, gramio_projection)
        for specimen in golden["specimens"]
    ]
    diagnostics = []
    for record in records:
        diagnostics.extend(record.get("diagnostics", []))
        for field in record.get("fields", []):
            diagnostics.extend(field.get("diagnostics", []))
    diagnostics.sort(key=lambda item: (item["path"], item["code"], item["detail"]))
    return {
        "format": "tba-provisional-evidence-v0",
        "status": "provisional; author-self-reviewed; second-person-review-pending; no contract accepted; no parser selected",
        "decisions": {
            "refs": list(DECISION_REFS),
            "scope": DECISION_SCOPE,
        },
        "source": golden["source"],
        "review": golden["review"],
        "inputs": {
            "golden_sha256": input_hashes["golden"],
            "tba_parser": {
                "revision": "b28b23b983ddd9ae616e699f2b3792c833bc9868",
                "sha256": input_hashes["tba"],
            },
            "gramio_parser": {
                "revision": "1eceae5b6adb8e7f7618a80e533404591f79dad6",
                "sha256": input_hashes["gramio"],
            },
            "html_sha256": input_hashes["html"],
        },
        "source_verification": source_verification,
        "specimens": records,
        "summary": summarize(records),
        "diagnostics": diagnostics,
        "limitations": [
            "the golden fixture is a manual reading of one mutable-URL capture; the author self-review is not a second-person review",
            "no Telegram contract, production parser or Teloxide mapping is selected",
            "parser agreement is evidence about these projections, not correctness or completeness",
            "conditional prose semantics remain unsupported and are not converted into requiredness",
            "multipart is derived from the absence of file-upload parameters, not from a documentation table cell",
            "units, transport/JSON-serialized representation and prose constraints not present as facets remain outside this fixture",
            "raw documentation descriptions are deliberately not retained; only short type tokens, names and line anchors are recorded",
            "a clean checkout cannot replay this run without the ignored capture and pinned parser outputs",
        ],
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--html", required=True, help="captured Bot API HTML bytes")
    parser.add_argument("--tba", required=True, help="pinned tba-parser JSON projection")
    parser.add_argument("--gramio", required=True, help="pinned GramIO JSON projection")
    parser.add_argument(
        "--golden",
        default=str(Path(__file__).with_name("specimens.json")),
        help="manually authored specimen fixture",
    )
    parser.add_argument("--output", required=True, help="deterministic JSON result path")
    parser.add_argument(
        "--allow-different-inputs",
        action="store_true",
        help="explicit research override for hashes; recorded as a limitation",
    )
    args = parser.parse_args(argv)

    html_path = Path(args.html)
    tba_path = Path(args.tba)
    gramio_path = Path(args.gramio)
    golden_path = Path(args.golden)

    html_hash = require_hash(html_path, EXPECTED_HTML_SHA256, "HTML", args.allow_different_inputs)
    tba_hash = require_hash(tba_path, EXPECTED_TBA_SHA256, "tba-parser projection", args.allow_different_inputs)
    gramio_hash = require_hash(gramio_path, EXPECTED_GRAMIO_SHA256, "GramIO projection", args.allow_different_inputs)

    golden = load_json(golden_path)
    if golden.get("format") != "tba-docs-specimen-golden-v0":
        raise InputError("unexpected golden fixture format")
    if golden["source"]["sha256"] != html_hash:
        raise InputError("golden source hash does not match the HTML input")

    source_verification = verify_source_lines(golden, html_path)
    tba_projection = load_json(tba_path)
    gramio_projection = load_json(gramio_path)
    document = build_document(
        golden,
        tba_projection,
        gramio_projection,
        source_verification,
        {
            "html": html_hash,
            "tba": tba_hash,
            "gramio": gramio_hash,
            "golden": sha256_path(golden_path),
        },
    )
    if args.allow_different_inputs:
        document["limitations"].append(
            "input hash override was used; this output is not the pinned baseline replay"
        )
    output_hash = write_json(args.output, document)
    print(json.dumps({"output": str(args.output), "sha256": output_hash, "summary": document["summary"]}, sort_keys=True))
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except InputError as error:
        print(f"error: {error}", file=sys.stderr)
        raise SystemExit(2)

#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Compare existing documentation-parser projections without parsing HTML."""

import argparse
import hashlib
import json
from pathlib import Path
import re
import sys
from urllib.parse import urlsplit

EXPECTED_TBA_SHA256 = "edb6fa2edd63125b74c8f66125a5af0073507723ad78af0dac5cb69055732127"
EXPECTED_GRAMIO_SHA256 = "ae794b60cd839172bf35b4625cfd1332ef774b9a55b3b5180d5797fb15ee6331"


def sha256(data):
    if isinstance(data, Path):
        data = data.read_bytes()
    elif not isinstance(data, bytes):
        data = json.dumps(data, sort_keys=True, ensure_ascii=False).encode()
    return hashlib.sha256(data).hexdigest()


def json_values_equal(left, right):
    """Compare JSON values without Python's bool-as-int equality shortcut."""
    if isinstance(left, bool) or isinstance(right, bool):
        return type(left) is bool and type(right) is bool and left is right
    if isinstance(left, (int, float)) or isinstance(right, (int, float)):
        return (
            isinstance(left, (int, float))
            and isinstance(right, (int, float))
            and left == right
        )
    if type(left) is not type(right):
        return False
    if isinstance(left, dict):
        return left.keys() == right.keys() and all(
            json_values_equal(left[key], right[key]) for key in left
        )
    if isinstance(left, list):
        return len(left) == len(right) and all(
            json_values_equal(a, b) for a, b in zip(left, right)
        )
    return left == right


class ProjectionDefect(ValueError):
    """Raised when an input projection has duplicate entity/field names."""

    def __init__(self, defects):
        self.defects = defects
        super().__init__(f"duplicate names in input projection: {defects}")


def _duplicate_name_defects(rows, key, projection, path):
    positions = {}
    for index, row in enumerate(rows):
        name = row.get(key)
        if name is not None:
            positions.setdefault(name, []).append(index)
    return [
        {
            "projection": projection,
            "path": path,
            "name": name,
            "indices": indices,
        }
        for name, indices in positions.items()
        if len(indices) > 1
    ]


def _unique_index(rows, key, projection, path):
    defects = _duplicate_name_defects(rows, key, projection, path)
    if defects:
        raise ProjectionDefect(defects)
    return {row[key]: row for row in rows}


def projection_name_defects(tba, gram):
    """Return duplicate method/object/argument/field names without collapsing them."""
    defects = []
    for projection_name, projection, side in (
        ("tba", tba, "tba"),
        ("gramio", gram, "gram"),
    ):
        for section in ("methods", "objects"):
            rows = projection.get(section, [])
            defects.extend(
                _duplicate_name_defects(rows, "name", projection_name, section)
            )
            field_key = "name" if side == "tba" else "key"
            field_collection = (
                "args" if section == "methods" and side == "tba" else
                "parameters" if section == "methods" else
                "fields"
            )
            for index, row in enumerate(rows):
                fields = field_rows(row, side, section)
                field_path = f"{section}[{index}].{field_collection}"
                defects.extend(
                    _duplicate_name_defects(
                        fields, field_key, projection_name, field_path
                    )
                )
    return defects


def tba_kind(value):
    kind = value.get("kind")
    return {"bool": "boolean", "or": "one_of"}.get(kind, kind)


def type_shape(value, side):
    """Keep only structural type information; do not conflate annotations."""
    if side == "tba":
        kind = tba_kind(value)
        if kind == "reference":
            return {"kind": kind, "name": value.get("name")}
        if kind == "array":
            return {"kind": kind, "items": type_shape(value["items"], side)}
        if kind == "one_of":
            return {
                "kind": kind,
                "variants": [type_shape(item, side) for item in value.get("items", [])],
            }
        return {"kind": kind}

    kind = value.get("type")
    if kind == "reference":
        reference = value.get("reference") or {}
        return {"kind": kind, "name": reference.get("name")}
    if kind == "array":
        return {
            "kind": kind,
            "items": type_shape(value.get("arrayOf") or {}, side),
        }
    if kind == "one_of":
        return {
            "kind": kind,
            "variants": [
                type_shape(item, side) for item in value.get("variants", [])
            ],
        }
    return {"kind": kind}


def annotations(value, side, path=""):
    """Collect constraints/markers by structural location, preserving roles."""
    result = {}

    def add(key, item):
        result[f"{path}.{key}" if path else key] = item

    def child_path(segment):
        return f"{path}.{segment}" if path else segment

    if side == "tba":
        for key in ("default", "min", "max", "min_len", "max_len", "one_of"):
            normalized_key = {
                "min_len": "minLen",
                "max_len": "maxLen",
                "one_of": "enum",
            }.get(key, key)
            # The TBA projection serializes absent Rust Options as null, and
            # its one_of Vec uses [] both for “no enum” and an empty enum.
            # Neither representation proves a source-level null/empty value.
            if (
                key in value
                and value[key] is not None
                and not (key == "one_of" and value[key] == [])
            ):
                add(normalized_key, value[key])
        kind = value.get("kind")
        if kind == "array" and isinstance(value.get("items"), dict):
            result.update(annotations(value["items"], side, child_path("items")))
        elif kind == "or":
            for index, item in enumerate(value.get("items", [])):
                result.update(
                    annotations(item, side, child_path(f"variants[{index}]"))
                )
        return result

    for key in (
        "default",
        "const",
        "min",
        "max",
        "minLen",
        "maxLen",
        "enum",
        "semanticType",
    ):
        if key in value:
            add(key, value[key])
    kind = value.get("type")
    if kind == "array" and isinstance(value.get("arrayOf"), dict):
        result.update(annotations(value["arrayOf"], side, child_path("items")))
    elif kind == "one_of":
        for index, item in enumerate(value.get("variants", [])):
            result.update(
                annotations(item, side, child_path(f"variants[{index}]"))
            )
    return result


def field_rows(row, side, section):
    if section == "methods":
        return row.get("args", []) if side == "tba" else row.get("parameters", [])
    return (
        row.get("data", {}).get("fields", [])
        if side == "tba"
        else row.get("fields", [])
    )


def field_name(value, side):
    return value.get("name") if side == "tba" else value.get("key")


def description_counts(left, right):
    exact = 0
    whitespace_equal = 0
    for a, b in zip(left, right):
        x, y = a.get("description"), b.get("description")
        if x == y:
            exact += 1
        if isinstance(x, str) and isinstance(y, str):
            if re.sub(r"\s+", " ", x).strip() == re.sub(r"\s+", " ", y).strip():
                whitespace_equal += 1
    return {"exact_equal": exact, "equal_after_whitespace_collapse": whitespace_equal}


def compare_record_descriptions(left_rows, right_rows):
    left = _unique_index(left_rows, "name", "tba", "records")
    right = _unique_index(right_rows, "name", "gramio", "records")
    exact = []
    whitespace_only = []
    non_whitespace = []
    for name in sorted(set(left) & set(right)):
        a = left[name].get("description")
        b = right[name].get("description")
        if a == b:
            exact.append(name)
        elif isinstance(a, str) and isinstance(b, str):
            if re.sub(r"\s+", " ", a).strip() == re.sub(r"\s+", " ", b).strip():
                whitespace_only.append(name)
            else:
                non_whitespace.append(name)
        else:
            non_whitespace.append(name)
    return {
        "compared": len(set(left) & set(right)),
        "exact_equal": len(exact),
        "equal_after_whitespace_collapse": len(exact) + len(whitespace_only),
        "whitespace_only_difference_paths": whitespace_only,
        "non_whitespace_difference_paths": non_whitespace,
    }


def link_fragment(value, side):
    if not isinstance(value, str) or not value:
        return None
    if side == "tba":
        return urlsplit(value).fragment or None
    return value[1:] if value.startswith("#") else value


def compare_record_links(left_rows, right_rows):
    left = _unique_index(left_rows, "name", "tba", "records")
    right = _unique_index(right_rows, "name", "gramio", "records")
    matched, missing_left, missing_right, mismatches = [], [], [], []
    for name in sorted(set(left) & set(right)):
        a = link_fragment(left[name].get("docs_link"), "tba")
        b = link_fragment(right[name].get("anchor"), "gram")
        if a is None:
            missing_left.append(name)
        if b is None:
            missing_right.append(name)
        if a is not None and b is not None and a == b:
            matched.append(name)
        elif a is not None and b is not None:
            mismatches.append({"record": name, "tba_fragment": a, "gramio_fragment": b})
    return {
        "common_records": len(set(left) & set(right)),
        "matching_link_fragments": matched,
        "tba_link_missing": missing_left,
        "gramio_anchor_missing": missing_right,
        "fragment_mismatches": mismatches,
        "tba_record_count": len(left),
        "tba_records_with_docs_link": sum(bool(row.get("docs_link")) for row in left.values()),
        "gramio_record_count": len(right),
        "gramio_records_with_anchor": sum(bool(row.get("anchor")) for row in right.values()),
    }


def parser_metadata_comparison(tba, gram):
    tba_version = tba.get("version")
    gram_version = gram.get("version")
    match = (
        re.fullmatch(r"(\d+)\.(\d+)(?:\.(\d+))?", tba_version)
        if isinstance(tba_version, str)
        else None
    )
    tba_major_minor = (
        [int(match.group(1)), int(match.group(2))] if match else None
    )
    gram_major_minor = None
    if isinstance(gram_version, dict):
        major, minor = gram_version.get("major"), gram_version.get("minor")
        if isinstance(major, int) and isinstance(minor, int):
            gram_major_minor = [major, minor]
    return {
        "tba_version_representation": "semver_string"
        if isinstance(tba_version, str)
        else "other_or_missing",
        "gramio_version_representation": "structured"
        if isinstance(gram_version, dict)
        else "other_or_missing",
        "tba_major_minor": tba_major_minor,
        "gramio_major_minor": gram_major_minor,
        "major_minor_match": (
            tba_major_minor == gram_major_minor
            if tba_major_minor is not None and gram_major_minor is not None
            else None
        ),
        "gramio_release_date": (
            gram_version.get("release_date")
            if isinstance(gram_version, dict)
            else None
        ),
        "recent_changes_present": {
            "tba": "recent_changes" in tba,
            "gramio": "recent_changes" in gram,
        },
    }


def annotation_comparison(left, right, path):
    left_annotations = annotations(left["type"], "tba")
    right_annotations = annotations(right, "gram")
    all_paths = sorted(set(left_annotations) | set(right_annotations))
    details = []
    counts = {}
    default_const_pairs = {}

    for default_path, left_value in left_annotations.items():
        if default_path != "default" and not default_path.endswith(".default"):
            continue
        const_path = default_path.removesuffix("default") + "const"
        if const_path in right_annotations:
            default_const_pairs[default_path] = (
                left_value,
                const_path,
                right_annotations[const_path],
            )
    paired_default_paths = set(default_const_pairs)
    paired_const_paths = {
        default_path.removesuffix("default") + "const"
        for default_path in paired_default_paths
    }

    def bump(key, bucket):
        counts.setdefault(key, {})
        counts[key][bucket] = counts[key].get(bucket, 0) + 1

    for annotation_path in all_paths:
        if (
            annotation_path in paired_default_paths
            or annotation_path in paired_const_paths
        ):
            continue
        has_left = annotation_path in left_annotations
        has_right = annotation_path in right_annotations
        left_value = left_annotations.get(annotation_path)
        right_value = right_annotations.get(annotation_path)
        left_key = annotation_path.rsplit(".", 1)[-1]

        if has_left and has_right:
            bucket = (
                "equal"
                if json_values_equal(left_value, right_value)
                else "different"
            )
            bump(left_key, bucket)
            if bucket == "different":
                details.append(
                    {
                        "path": path,
                        "annotation_path": annotation_path,
                        "annotation": left_key,
                    }
                )
        elif has_left:
            bucket = "tba_only"
            bump(left_key, bucket)
            details.append(
                {
                    "path": path,
                    "annotation_path": annotation_path,
                    "annotation": left_key,
                    "presence": "tba_only",
                }
            )
        elif has_right:
            bucket = "gramio_only"
            bump(left_key, bucket)
            details.append(
                {
                    "path": path,
                    "annotation_path": annotation_path,
                    "annotation": left_key,
                    "presence": "gramio_only",
                }
            )

    # A default and a literal constant are intentionally not normalized to
    # the same semantic role. Record exact value equality only as a diagnostic.
    for default_path, (left_value, const_path, right_value) in (
        default_const_pairs.items()
    ):
        same = json_values_equal(left_value, right_value)
        bump("default_vs_const", "same_value" if same else "different_value")
        details.append(
            {
                "path": path,
                "annotation_path": default_path,
                "paired_annotation_path": const_path,
                "annotation": "default_vs_const",
                "same_value": same,
            }
        )

    return counts, details


def compare_fields(left_rows, right_rows, section):
    left = _unique_index(left_rows, "name", "tba", f"{section}.records")
    right = _unique_index(right_rows, "name", "gramio", f"{section}.records")
    name_only_left = sorted(set(left) - set(right))
    name_only_right = sorted(set(right) - set(left))
    missing, extra, required, shapes = [], [], [], []
    annotation_counts = {}
    annotation_differences = []
    matched_count = 0
    descriptions_left, descriptions_right = [], []
    description_whitespace_paths, description_non_whitespace_paths = [], []

    for record in sorted(set(left) & set(right)):
        a = _unique_index(
            field_rows(left[record], "tba", section),
            "name",
            "tba",
            f"{section}.{record}.fields",
        )
        b = _unique_index(
            field_rows(right[record], "gram", section),
            "key",
            "gramio",
            f"{section}.{record}.fields",
        )
        missing.extend((record, key) for key in sorted(set(a) - set(b)))
        extra.extend((record, key) for key in sorted(set(b) - set(a)))
        for key in sorted(set(a) & set(b)):
            matched_count += 1
            x, y = a[key], b[key]
            descriptions_left.append(x)
            descriptions_right.append(y)
            left_description = x.get("description")
            right_description = y.get("description")
            if left_description != right_description:
                description_path = f"{section}.{record}.{key}"
                if (
                    isinstance(left_description, str)
                    and isinstance(right_description, str)
                    and re.sub(r"\s+", " ", left_description).strip()
                    == re.sub(r"\s+", " ", right_description).strip()
                ):
                    description_whitespace_paths.append(description_path)
                else:
                    description_non_whitespace_paths.append(description_path)
            if x.get("required") != y.get("required"):
                required.append(
                    {
                        "record": record,
                        "field": key,
                        "tba": x.get("required"),
                        "gramio": y.get("required"),
                    }
                )
            left_shape = type_shape(x["type"], "tba")
            right_shape = type_shape(y, "gram")
            if left_shape != right_shape:
                shapes.append(
                    {
                        "record": record,
                        "field": key,
                        "tba": left_shape,
                        "gramio": right_shape,
                    }
                )
            counts, details = annotation_comparison(
                x, y, f"{section}.{record}.{key}"
            )
            for annotation, buckets in counts.items():
                target = annotation_counts.setdefault(annotation, {})
                for bucket, count in buckets.items():
                    target[bucket] = target.get(bucket, 0) + count
            annotation_differences.extend(details)

    return {
        "records": len(set(left) & set(right)),
        "field_or_argument_pairs": matched_count,
        "record_names_only_tba": name_only_left,
        "record_names_only_gramio": name_only_right,
        "field_names_missing_in_gramio": missing,
        "field_names_extra_in_gramio": extra,
        "requiredness_mismatches": required,
        "type_shape_mismatches": shapes,
        "annotation_comparison": {
            "property_counts": annotation_counts,
            "differences": annotation_differences,
        },
        "description_comparison": {
            **description_counts(descriptions_left, descriptions_right),
            "whitespace_only_difference_paths": description_whitespace_paths,
            "non_whitespace_difference_paths": description_non_whitespace_paths,
        },
    }


def return_type_comparison(tba_methods, gram_methods):
    left = _unique_index(tba_methods, "name", "tba", "methods")
    right = _unique_index(gram_methods, "name", "gramio", "methods")
    shape_mismatches = []
    annotation_counts = {}
    annotation_differences = []
    for name in sorted(set(left) & set(right)):
        a = {"type": left[name]["return_type"]}
        b = right[name]["returns"]
        left_shape = type_shape(a["type"], "tba")
        right_shape = type_shape(b, "gram")
        if left_shape != right_shape:
            shape_mismatches.append(
                {"method": name, "tba": left_shape, "gramio": right_shape}
            )
        counts, details = annotation_comparison(
            a, b, f"methods.{name}.return"
        )
        for annotation, buckets in counts.items():
            target = annotation_counts.setdefault(annotation, {})
            for bucket, count in buckets.items():
                target[bucket] = target.get(bucket, 0) + count
        annotation_differences.extend(details)
    return {
        "matched_methods": len(set(left) & set(right)),
        "type_shape_mismatches": shape_mismatches,
        "annotation_comparison": {
            "property_counts": annotation_counts,
            "differences": annotation_differences,
        },
    }


def union_signature_tba(row):
    data = row.get("data", {})
    if data.get("kind") != "elements":
        return None
    return [type_shape(item, "tba") for item in data.get("items", [])]


def union_signature_gram(row):
    if row.get("type") != "oneOf":
        return None
    return [type_shape(item, "gram") for item in row.get("oneOf", [])]


def object_shape_comparison(tba, gram):
    tba_rows = _unique_index(
        tba.get("objects", []), "name", "tba", "objects"
    )
    gram_rows = _unique_index(
        gram.get("objects", []), "name", "gramio", "objects"
    )
    tba_counts, gram_counts = {}, {}
    for row in tba_rows.values():
        kind = row.get("data", {}).get("kind", "missing")
        tba_counts[kind] = tba_counts.get(kind, 0) + 1
    for row in gram_rows.values():
        kind = row.get("type", "missing")
        gram_counts[kind] = gram_counts.get(kind, 0) + 1

    shape_mismatches, union_mismatches = [], []
    for name in sorted(set(tba_rows) & set(gram_rows)):
        left_kind = tba_rows[name].get("data", {}).get("kind", "missing")
        right_kind = gram_rows[name].get("type", "missing")
        left_union = union_signature_tba(tba_rows[name])
        right_union = union_signature_gram(gram_rows[name])
        # The two parsers use different labels for the same object schema form.
        mapped_left = {"fields": "fields", "elements": "oneOf"}.get(
            left_kind, left_kind
        )
        if mapped_left != right_kind:
            shape_mismatches.append(
                {"object": name, "tba_shape": left_kind, "gramio_shape": right_kind}
            )
        if left_union is not None or right_union is not None:
            if left_union != right_union:
                union_mismatches.append(
                    {"object": name, "tba_variants": left_union, "gramio_variants": right_union}
                )
    return {
        "tba_object_count": len(tba_rows),
        "gramio_object_count": len(gram_rows),
        "names_only_tba": sorted(set(tba_rows) - set(gram_rows)),
        "names_only_gramio": sorted(set(gram_rows) - set(tba_rows)),
        "shape_counts": {"tba": tba_counts, "gramio": gram_counts},
        "shape_mismatches": shape_mismatches,
        "union_variant_mismatches": union_mismatches,
    }


def gram_semantic_markers(gram):
    counts, paths = {}, {}

    def add(value, path):
        marker = value.get("semanticType")
        if isinstance(marker, str):
            counts[marker] = counts.get(marker, 0) + 1
            paths.setdefault(marker, []).append(path)
        for index, variant in enumerate(value.get("variants", [])):
            add(variant, f"{path}.variants[{index}]")
        if isinstance(value.get("arrayOf"), dict):
            add(value["arrayOf"], f"{path}.arrayOf")

    for section in ("methods", "objects"):
        for row in gram.get(section, []):
            if row.get("semanticType"):
                marker = row["semanticType"]
                counts[marker] = counts.get(marker, 0) + 1
                paths.setdefault(marker, []).append(f"{section}.{row['name']}")
            for item in field_rows(row, "gram", section):
                add(item, f"{section}.{row['name']}.{field_name(item, 'gram')}")
            if section == "methods":
                add(row.get("returns", {}), f"methods.{row['name']}.returns")
            elif row.get("type") == "oneOf":
                for index, variant in enumerate(row.get("oneOf", [])):
                    add(variant, f"objects.{row['name']}.oneOf[{index}]")
    return {
        "counts": counts,
        "paths": {key: sorted(value) for key, value in paths.items()},
    }


def iter_references(value):
    if isinstance(value, dict):
        reference = value.get("reference")
        if isinstance(reference, dict) and reference.get("name"):
            yield reference
        for key, item in value.items():
            if key != "description":
                yield from iter_references(item)
    elif isinstance(value, list):
        for item in value:
            yield from iter_references(item)


def gram_reference_inventory(gram):
    objects = _unique_index(
        gram.get("objects", []), "name", "gramio", "objects"
    )
    references = []
    anchor_mismatches = []
    missing_reference_anchors = []

    def visit(value, path):
        if isinstance(value, dict):
            reference = value.get("reference")
            if isinstance(reference, dict):
                name = reference.get("name")
                if name and name not in objects:
                    references.append({"path": path, "name": name})
                elif name:
                    reference_anchor = reference.get("anchor")
                    target_anchor = objects[name].get("anchor")
                    if not reference_anchor:
                        missing_reference_anchors.append(
                            {"path": path, "name": name}
                        )
                    elif reference_anchor != target_anchor:
                        anchor_mismatches.append(
                            {
                                "path": path,
                                "name": name,
                                "reference_anchor": reference_anchor,
                                "target_anchor": target_anchor,
                            }
                        )
            for key, item in value.items():
                if key != "description":
                    visit(item, f"{path}.{key}")
        elif isinstance(value, list):
            for index, item in enumerate(value):
                visit(item, f"{path}[{index}]")

    for section in ("methods", "objects"):
        for row in gram.get(section, []):
            visit(row, f"{section}.{row['name']}")
    all_references = [
        reference
        for section in ("methods", "objects")
        for row in gram.get(section, [])
        for reference in iter_references(row)
    ]
    return {
        "resolved_reference_count": sum(
            reference["name"] in objects for reference in all_references
        ),
        "unresolved_reference_count": len(references),
        "reference_target_anchor_mismatches": anchor_mismatches,
        "references_missing_anchor": missing_reference_anchors,
        "references_to_omitted_currencies_input": [
            item for item in references if item["name"] == "Currencies"
        ],
        "other_unresolved_references": [
            item for item in references if item["name"] != "Currencies"
        ],
    }


def selected_annotation_paths(
    differences, annotation, *, presence=None, same_value=None
):
    selected = [
        item for item in differences if item["annotation"] == annotation
    ]
    if presence is not None:
        selected = [item for item in selected if item.get("presence") == presence]
    if same_value is not None:
        selected = [
            item for item in selected if item.get("same_value") is same_value
        ]
    return sorted(
        [
            {
                "path": item["path"],
                "annotation_path": item["annotation_path"],
                **(
                    {"paired_annotation_path": item["paired_annotation_path"]}
                    if "paired_annotation_path" in item
                    else {}
                ),
            }
            for item in selected
        ],
        key=lambda item: (
            item["path"],
            item["annotation_path"],
            item.get("paired_annotation_path", ""),
        ),
    )


def compact_report(output):
    def annotation_differences(section):
        return section["annotation_comparison"]["differences"]

    method_parameters = output["methods"]["parameters"]
    object_fields = output["object_fields"]
    method_returns = output["methods"]["return_types"]

    def selected_paths(section, annotation, *, presence=None, same_value=None):
        return selected_annotation_paths(
            annotation_differences(section),
            annotation,
            presence=presence,
            same_value=same_value,
        )

    return {
        "scope": output["scope"],
        "input_sha256": output["input_sha256"],
        "version_claims": output["version_claims"],
        "parser_metadata_comparison": output["parser_metadata_comparison"],
        "methods": {
            "counts": {
                "tba": output["methods"]["tba_count"],
                "gramio": output["methods"]["gramio_count"],
                "common": method_parameters["records"],
                "parameters_compared": method_parameters["field_or_argument_pairs"],
            },
            "name_or_requiredness_mismatches": {
                "method_names": {
                    "tba_only": output["methods"]["names_only_tba"],
                    "gramio_only": output["methods"]["names_only_gramio"],
                },
                "parameter_names_missing_in_gramio": method_parameters[
                    "field_names_missing_in_gramio"
                ],
                "parameter_names_extra_in_gramio": method_parameters[
                    "field_names_extra_in_gramio"
                ],
                "requiredness": method_parameters["requiredness_mismatches"],
            },
            "parameter_type_shape_mismatches": method_parameters[
                "type_shape_mismatches"
            ],
            "parameter_annotation_differences": {
                "enum_value_mismatch_paths": selected_paths(
                    method_parameters, "enum"
                ),
                "tba_default_only_paths": selected_paths(
                    method_parameters, "default", presence="tba_only"
                ),
                "gramio_default_only_paths": selected_paths(
                    method_parameters, "default", presence="gramio_only"
                ),
                "semantic_marker_only_in_gramio_paths": selected_paths(
                    method_parameters, "semanticType", presence="gramio_only"
                ),
                "property_counts": method_parameters["annotation_comparison"][
                    "property_counts"
                ],
            },
            "return_type_shape_mismatches": method_returns[
                "type_shape_mismatches"
            ],
            "return_default_vs_const_paths": selected_paths(
                method_returns, "default_vs_const", same_value=True
            ),
            "multipart": output["methods"]["multipart"],
            "parameter_description_equality_counts": method_parameters[
                "description_comparison"
            ],
            "method_description_comparison": output[
                "method_description_comparison"
            ],
            "method_link_comparison": output["method_link_comparison"],
        },
        "objects": {
            "shape_inventory": output["objects"],
            "field_counts": {
                "common_objects": object_fields["records"],
                "field_pairs_compared": object_fields["field_or_argument_pairs"],
            },
            "field_name_or_requiredness_mismatches": {
                "field_names_missing_in_gramio": object_fields[
                    "field_names_missing_in_gramio"
                ],
                "field_names_extra_in_gramio": object_fields[
                    "field_names_extra_in_gramio"
                ],
                "requiredness": object_fields["requiredness_mismatches"],
            },
            "field_type_shape_mismatches": object_fields[
                "type_shape_mismatches"
            ],
            "field_annotation_differences": {
                "default_vs_const": {
                    "paths": selected_paths(
                        object_fields, "default_vs_const", same_value=True
                    ),
                    "different_value_paths": selected_paths(
                        object_fields, "default_vs_const", same_value=False
                    ),
                },
                "enum_value_mismatch_paths": selected_paths(
                    object_fields, "enum"
                ),
                "tba_default_only_paths": selected_paths(
                    object_fields, "default", presence="tba_only"
                ),
                "gramio_default_only_paths": selected_paths(
                    object_fields, "default", presence="gramio_only"
                ),
                "semantic_marker_only_in_gramio_paths": selected_paths(
                    object_fields, "semanticType", presence="gramio_only"
                ),
                "property_counts": object_fields["annotation_comparison"][
                    "property_counts"
                ],
            },
            "field_description_equality_counts": object_fields[
                "description_comparison"
            ],
            "object_description_comparison": output[
                "object_description_comparison"
            ],
            "object_link_comparison": output["object_link_comparison"],
        },
        "gramio_semantic_markers": output["gramio_semantic_markers"],
        "gramio_reference_inventory": output["gramio_reference_inventory"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tba", type=Path, required=True)
    parser.add_argument("--gramio", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--allow-different-hashes", action="store_true")
    parser.add_argument("--compact", action="store_true")
    args = parser.parse_args()
    tba_path, gram_path = args.tba.resolve(), args.gramio.resolve()
    tba_hash, gram_hash = sha256(tba_path), sha256(gram_path)
    if not args.allow_different_hashes:
        if (
            tba_hash != EXPECTED_TBA_SHA256
            or gram_hash != EXPECTED_GRAMIO_SHA256
        ):
            parser.error("input output hash does not match the pinned P0-04 projections")

    tba = json.loads(tba_path.read_text())
    gram = json.loads(gram_path.read_text())
    projection_defects = projection_name_defects(tba, gram)
    if projection_defects:
        result = {
            "status": "invalid_input_projection",
            "input_sha256": {
                "tba_projection": tba_hash,
                "gramio_projection": gram_hash,
            },
            "projection_defects": projection_defects,
        }
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(
            json.dumps(result, indent=2, ensure_ascii=False) + "\n"
        )
        print(
            json.dumps(
                {
                    "status": result["status"],
                    "projection_defects": len(projection_defects),
                    "report_sha256": sha256(args.output),
                },
                sort_keys=True,
            )
        )
        return 2

    tba_methods = _unique_index(
        tba.get("methods", []), "name", "tba", "methods"
    )
    gram_methods = _unique_index(
        gram.get("methods", []), "name", "gramio", "methods"
    )
    multipart_tba = {
        row["name"] for row in tba.get("methods", []) if row.get("hasMultipart")
    }
    multipart_gram = {
        row["name"] for row in gram.get("methods", []) if row.get("hasMultipart")
    }
    output = {
        "scope": (
            "same-capture parser projection comparison; no raw HTML, descriptions "
            "or full parser outputs retained"
        ),
        "input_sha256": {
            "tba_projection": tba_hash,
            "gramio_projection": gram_hash,
        },
        "version_claims": {
            "tba_parser": tba.get("version"),
            "gramio": gram.get("version"),
        },
        "parser_metadata_comparison": parser_metadata_comparison(tba, gram),
        "methods": {
            "tba_count": len(tba_methods),
            "gramio_count": len(gram_methods),
            "names_only_tba": sorted(set(tba_methods) - set(gram_methods)),
            "names_only_gramio": sorted(set(gram_methods) - set(tba_methods)),
            "parameters": compare_fields(
                tba.get("methods", []), gram.get("methods", []), "methods"
            ),
            "return_types": return_type_comparison(
                tba.get("methods", []), gram.get("methods", [])
            ),
            "multipart": {
                "tba_count": len(multipart_tba),
                "gramio_count": len(multipart_gram),
                "names_only_tba": sorted(multipart_tba - multipart_gram),
                "names_only_gramio": sorted(multipart_gram - multipart_tba),
            },
        },
        "method_description_comparison": compare_record_descriptions(
            tba.get("methods", []), gram.get("methods", [])
        ),
        "method_link_comparison": compare_record_links(
            tba.get("methods", []), gram.get("methods", [])
        ),
        "objects": object_shape_comparison(tba, gram),
        "object_fields": compare_fields(
            tba.get("objects", []), gram.get("objects", []), "objects"
        ),
        "object_description_comparison": compare_record_descriptions(
            tba.get("objects", []), gram.get("objects", [])
        ),
        "object_link_comparison": compare_record_links(
            tba.get("objects", []), gram.get("objects", [])
        ),
        "gramio_semantic_markers": gram_semantic_markers(gram),
        "gramio_reference_inventory": gram_reference_inventory(gram),
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    result = compact_report(output) if args.compact else output
    args.output.write_text(json.dumps(result, indent=2, ensure_ascii=False) + "\n")
    print(
        json.dumps(
            {
                "methods": output["methods"]["tba_count"],
                "method_parameter_shape_mismatches": len(
                    output["methods"]["parameters"]["type_shape_mismatches"]
                ),
                "method_return_shape_mismatches": len(
                    output["methods"]["return_types"]["type_shape_mismatches"]
                ),
                "objects_tba": output["objects"]["tba_object_count"],
                "objects_gramio": output["objects"]["gramio_object_count"],
                "object_shape_mismatches": len(
                    output["objects"]["shape_mismatches"]
                ),
                "object_field_shape_mismatches": len(
                    output["object_fields"]["type_shape_mismatches"]
                ),
                "union_variant_mismatches": len(
                    output["objects"]["union_variant_mismatches"]
                ),
                "multipart_disagreements": len(
                    output["methods"]["multipart"]["names_only_tba"]
                )
                + len(output["methods"]["multipart"]["names_only_gramio"]),
                "unresolved_currencies_refs": len(
                    output["gramio_reference_inventory"][
                        "references_to_omitted_currencies_input"
                    ]
                ),
                "other_unresolved_references": len(
                    output["gramio_reference_inventory"][
                        "other_unresolved_references"
                    ]
                ),
                "report_sha256": sha256(args.output),
            },
            sort_keys=True,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())

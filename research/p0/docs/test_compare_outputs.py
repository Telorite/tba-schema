#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Independent synthetic checks for the documentation-output comparator."""

import unittest

from compare_outputs import (
    annotation_comparison,
    annotations,
    compare_fields,
    compare_record_descriptions,
    compare_record_links,
    gram_reference_inventory,
    json_values_equal,
    parser_metadata_comparison,
    projection_name_defects,
    selected_annotation_paths,
    type_shape,
)


class TypeShapeTests(unittest.TestCase):
    def test_nested_array_union_reference_shape_normalizes(self):
        tba = {
            "kind": "array",
            "items": {
                "kind": "or",
                "items": [
                    {"kind": "reference", "name": "Widget"},
                    {"kind": "string"},
                ],
            },
        }
        gramio = {
            "type": "array",
            "arrayOf": {
                "type": "one_of",
                "variants": [
                    {"type": "reference", "reference": {"name": "Widget"}},
                    {"type": "string"},
                ],
            },
        }
        self.assertEqual(type_shape(tba, "tba"), type_shape(gramio, "gram"))

    def test_input_file_union_is_not_plain_string(self):
        tba = {"kind": "string"}
        gramio = {
            "type": "one_of",
            "variants": [
                {"type": "reference", "reference": {"name": "InputFile"}},
                {"type": "string"},
            ],
        }
        self.assertNotEqual(type_shape(tba, "tba"), type_shape(gramio, "gram"))


class AnnotationTests(unittest.TestCase):
    def test_default_and_const_are_not_collapsed_even_when_values_match(self):
        left = {"type": {"kind": "bool", "default": True}}
        right = {"type": "boolean", "const": True}
        counts, differences = annotation_comparison(left, right, "objects.Sample.flag")
        self.assertEqual(
            counts,
            {"default_vs_const": {"same_value": 1}},
        )
        self.assertEqual(
            differences,
            [
                {
                    "path": "objects.Sample.flag",
                    "annotation_path": "default",
                    "paired_annotation_path": "const",
                    "annotation": "default_vs_const",
                    "same_value": True,
                }
            ],
        )

    def test_default_const_equality_distinguishes_boolean_from_number(self):
        left = {"type": {"kind": "bool", "default": True}}
        right = {"type": "boolean", "const": 1}
        counts, differences = annotation_comparison(
            left, right, "objects.Sample.flag"
        )
        self.assertEqual(
            counts,
            {"default_vs_const": {"different_value": 1}},
        )
        self.assertEqual(
            differences,
            [
                {
                    "path": "objects.Sample.flag",
                    "annotation_path": "default",
                    "paired_annotation_path": "const",
                    "annotation": "default_vs_const",
                    "same_value": False,
                }
            ],
        )

    def test_equivalent_enum_representation_is_not_a_difference(self):
        left = {"type": {"kind": "integer", "one_of": [1, 2]}}
        right = {"type": "integer", "enum": [1, 2]}
        counts, differences = annotation_comparison(left, right, "methods.sample.mode")
        self.assertEqual(counts, {"enum": {"equal": 1}})
        self.assertEqual(differences, [])

    def test_json_comparison_distinguishes_booleans_from_numbers_recursively(self):
        self.assertFalse(json_values_equal(True, 1))
        self.assertFalse(json_values_equal(False, 0))
        self.assertFalse(json_values_equal([True, {"value": False}], [1, {"value": 0}]))
        self.assertTrue(json_values_equal([1, {"value": 2.0}], [1.0, {"value": 2}]))

    def test_bool_and_number_annotation_values_are_different(self):
        left = {"type": {"kind": "integer", "one_of": [True]}}
        right = {"type": "integer", "enum": [1]}
        counts, differences = annotation_comparison(left, right, "objects.Sample.mode")
        self.assertEqual(counts, {"enum": {"different": 1}})
        self.assertEqual(
            differences,
            [
                {
                    "path": "objects.Sample.mode",
                    "annotation_path": "enum",
                    "annotation": "enum",
                }
            ],
        )

    def test_numeric_int_and_float_annotation_values_are_equivalent(self):
        left = {"type": {"kind": "integer", "one_of": [1]}}
        right = {"type": "integer", "enum": [1.0]}
        counts, differences = annotation_comparison(left, right, "objects.Sample.mode")
        self.assertEqual(counts, {"enum": {"equal": 1}})
        self.assertEqual(differences, [])

    def test_explicit_null_and_missing_annotation_remain_distinct(self):
        left = {"type": {"kind": "string"}}
        right = {"type": "string", "default": None}
        self.assertEqual(annotations(right, "gram"), {"default": None})
        counts, differences = annotation_comparison(left, right, "objects.Sample.value")
        self.assertEqual(counts, {"default": {"gramio_only": 1}})
        self.assertEqual(
            differences,
            [
                {
                    "path": "objects.Sample.value",
                    "annotation_path": "default",
                    "annotation": "default",
                    "presence": "gramio_only",
                }
            ],
        )

    def test_empty_enum_is_preserved_when_projection_distinguishes_it(self):
        left = {"type": {"kind": "integer", "one_of": []}}
        right = {"type": "integer", "enum": []}
        self.assertEqual(annotations(left["type"], "tba"), {})
        self.assertEqual(annotations(right, "gram"), {"enum": []})
        counts, differences = annotation_comparison(left, right, "objects.Sample.mode")
        self.assertEqual(counts, {"enum": {"gramio_only": 1}})
        self.assertEqual(
            differences,
            [
                {
                    "path": "objects.Sample.mode",
                    "annotation_path": "enum",
                    "annotation": "enum",
                    "presence": "gramio_only",
                }
            ],
        )

    def test_nested_annotation_path_is_retained(self):
        left = {
            "type": {
                "kind": "or",
                "items": [
                    {"kind": "string"},
                    {"kind": "integer", "one_of": [True]},
                ],
            }
        }
        right = {
            "type": "one_of",
            "variants": [
                {"type": "string"},
                {"type": "integer", "enum": [1]},
            ],
        }
        counts, differences = annotation_comparison(
            left, right, "objects.Sample.mode"
        )
        self.assertEqual(counts, {"enum": {"different": 1}})
        self.assertEqual(differences[0]["annotation_path"], "variants[1].enum")
        self.assertEqual(
            selected_annotation_paths(differences, "enum"),
            [
                {
                    "path": "objects.Sample.mode",
                    "annotation_path": "variants[1].enum",
                }
            ],
        )

    def test_semantic_marker_remains_an_explicit_one_sided_fact(self):
        left = {"type": {"kind": "string"}}
        right = {"type": "string", "semanticType": "formattable"}
        counts, differences = annotation_comparison(left, right, "methods.sample.text")
        self.assertEqual(counts, {"semanticType": {"gramio_only": 1}})
        self.assertEqual(differences[0]["presence"], "gramio_only")


class FieldComparisonTests(unittest.TestCase):
    def test_description_change_does_not_change_type_shape(self):
        left = [
            {
                "name": "sample",
                "args": [
                    {
                        "name": "value",
                        "required": True,
                        "type": {"kind": "string"},
                        "description": "left wording",
                    }
                ],
            }
        ]
        right = [
            {
                "name": "sample",
                "parameters": [
                    {
                        "key": "value",
                        "required": True,
                        "type": "string",
                        "description": "right wording",
                    }
                ],
            }
        ]
        result = compare_fields(left, right, "methods")
        self.assertEqual(result["type_shape_mismatches"], [])
        self.assertEqual(result["requiredness_mismatches"], [])
        self.assertEqual(
            result["description_comparison"],
            {
                "exact_equal": 0,
                "equal_after_whitespace_collapse": 0,
                "whitespace_only_difference_paths": [],
                "non_whitespace_difference_paths": ["methods.sample.value"],
            },
        )

    def test_record_descriptions_separate_whitespace_from_content(self):
        left = [
            {"name": "same", "description": "same"},
            {"name": "space", "description": "some  text"},
            {"name": "content", "description": "left"},
        ]
        right = [
            {"name": "same", "description": "same"},
            {"name": "space", "description": "some text"},
            {"name": "content", "description": "right"},
        ]
        result = compare_record_descriptions(left, right)
        self.assertEqual(result["exact_equal"], 1)
        self.assertEqual(result["equal_after_whitespace_collapse"], 2)
        self.assertEqual(result["whitespace_only_difference_paths"], ["space"])
        self.assertEqual(result["non_whitespace_difference_paths"], ["content"])

    def test_method_url_fragment_matches_gramio_anchor(self):
        left = [
            {"name": "getMe", "docs_link": "https://core.telegram.org/bots/api#getme"},
            {"name": "sendMessage", "docs_link": "https://core.telegram.org/bots/api#sendmessage"},
        ]
        right = [
            {"name": "getMe", "anchor": "#getme"},
            {"name": "sendMessage", "anchor": "#different"},
        ]
        result = compare_record_links(left, right)
        self.assertEqual(result["matching_link_fragments"], ["getMe"])
        self.assertEqual(
            result["fragment_mismatches"],
            [
                {
                    "record": "sendMessage",
                    "tba_fragment": "sendmessage",
                    "gramio_fragment": "different",
                }
            ],
        )
        missing = compare_record_links(
            [{"name": "unlinked"}], [{"name": "unlinked"}]
        )
        self.assertEqual(missing["tba_link_missing"], ["unlinked"])
        self.assertEqual(missing["gramio_anchor_missing"], ["unlinked"])

    def test_parser_version_metadata_keeps_source_representations_distinct(self):
        result = parser_metadata_comparison(
            {"version": "10.5.0", "recent_changes": "release notes"},
            {
                "version": {
                    "major": 10,
                    "minor": 5,
                    "release_date": {"year": 2026, "month": 11, "day": 22},
                }
            },
        )
        self.assertEqual(result["tba_version_representation"], "semver_string")
        self.assertEqual(result["gramio_version_representation"], "structured")
        self.assertEqual(result["tba_major_minor"], [10, 5])
        self.assertEqual(result["gramio_major_minor"], [10, 5])
        self.assertTrue(result["major_minor_match"])
        self.assertEqual(
            result["recent_changes_present"], {"tba": True, "gramio": False}
        )

    def test_reference_inventory_checks_target_anchors_and_unresolved_refs(self):
        gramio = {
            "methods": [
                {
                    "name": "sample",
                    "returns": {
                        "type": "reference",
                        "reference": {"name": "Widget", "anchor": "#widget"},
                    },
                }
            ],
            "objects": [
                {
                    "name": "Widget",
                    "anchor": "#widget",
                    "type": "fields",
                    "fields": [
                        {
                            "key": "other",
                            "type": "reference",
                            "reference": {
                                "name": "Other",
                                "anchor": "#wrong-anchor",
                            },
                        },
                        {
                            "key": "currency",
                            "type": "reference",
                            "reference": {
                                "name": "Currencies",
                                "anchor": "#currencies",
                            },
                        },
                    ],
                },
                {"name": "Other", "anchor": "#other", "type": "fields"},
            ],
        }
        result = gram_reference_inventory(gramio)
        self.assertEqual(result["resolved_reference_count"], 2)
        self.assertEqual(result["unresolved_reference_count"], 1)
        self.assertEqual(
            result["reference_target_anchor_mismatches"],
            [
                {
                    "path": "objects.Widget.fields[0]",
                    "name": "Other",
                    "reference_anchor": "#wrong-anchor",
                    "target_anchor": "#other",
                }
            ],
        )
        self.assertEqual(
            result["references_to_omitted_currencies_input"],
            [{"path": "objects.Widget.fields[1]", "name": "Currencies"}],
        )


class ProjectionValidationTests(unittest.TestCase):
    def test_duplicate_record_and_field_names_are_reported_with_occurrences(self):
        tba = {
            "methods": [
                {
                    "name": "sample",
                    "args": [{"name": "value"}, {"name": "value"}],
                },
                {"name": "sample", "args": []},
            ]
        }
        gramio = {"methods": [], "objects": []}
        self.assertEqual(
            projection_name_defects(tba, gramio),
            [
                {
                    "projection": "tba",
                    "path": "methods",
                    "name": "sample",
                    "indices": [0, 1],
                },
                {
                    "projection": "tba",
                    "path": "methods[0].args",
                    "name": "value",
                    "indices": [0, 1],
                },
            ],
        )

    def test_compare_fields_fails_closed_on_duplicate_names(self):
        rows = [
            {"name": "sample", "args": []},
            {"name": "sample", "args": []},
        ]
        with self.assertRaises(ValueError) as error:
            compare_fields(rows, [], "methods")
        self.assertIn("duplicate names", str(error.exception))


if __name__ == "__main__":
    unittest.main()

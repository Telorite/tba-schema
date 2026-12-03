#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Independent synthetic checks for the documentation-output comparator."""

import unittest

from compare_outputs import (
    annotation_comparison,
    compare_fields,
    compare_record_descriptions,
    compare_record_links,
    gram_reference_inventory,
    parser_metadata_comparison,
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
                    "annotation": "default_vs_const",
                    "same_value": True,
                }
            ],
        )

    def test_equivalent_enum_representation_is_not_a_difference(self):
        left = {"type": {"kind": "integer", "one_of": [1, 2]}}
        right = {"type": "integer", "enum": [1, 2]}
        counts, differences = annotation_comparison(left, right, "methods.sample.mode")
        self.assertEqual(counts, {"enum": {"equal": 1}})
        self.assertEqual(differences, [])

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


if __name__ == "__main__":
    unittest.main()

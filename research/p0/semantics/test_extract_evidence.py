#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Unit tests for the provisional docs evidence-record harness."""

import json
from pathlib import Path
import sys
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import extract_evidence as evidence  # noqa: E402


GOLDEN_PATH = HERE / "specimens.json"
HTML_PATH = evidence.ROOT / "target/research/docs-capture-2026-12-02/core.telegram.org_bots_api.body"
TBA_PATH = evidence.ROOT / "target/research/p0-docs-extraction/tba-parser-final-check2-output.json"
GRAMIO_PATH = evidence.ROOT / "target/research/p0-docs-extraction/gramio-tracked-harness-output.json"


def load_golden():
    return json.loads(GOLDEN_PATH.read_text(encoding="utf-8"))


class GoldenFixtureTests(unittest.TestCase):
    def test_five_specimens_and_field_count(self):
        golden = load_golden()
        self.assertEqual(
            tuple(specimen["name"] for specimen in golden["specimens"]),
            evidence.EXPECTED_SPECIMENS,
        )
        self.assertEqual(
            sum(len(specimen["fields"]) for specimen in golden["specimens"]),
            36,
        )

    def test_literal_true_is_not_default(self):
        golden = load_golden()
        user = next(specimen for specimen in golden["specimens"] if specimen["name"] == "User")
        literal_fields = [
            field for field in user["fields"] if field["facets"].get("literal_true") is True
        ]
        self.assertEqual(
            [field["name"] for field in literal_fields],
            ["is_premium", "added_to_attachment_menu"],
        )
        for field in literal_fields:
            self.assertEqual(field["declared_type"], "True")
            self.assertNotIn("default", field["facets"])
            self.assertFalse(field["required"])

    def test_conditional_presence_is_explicitly_unsupported(self):
        golden = load_golden()
        send_message = next(
            specimen for specimen in golden["specimens"] if specimen["name"] == "sendMessage"
        )
        by_name = {field["name"]: field for field in send_message["fields"]}
        for name in ("chat_id", "direct_messages_topic_id"):
            condition = by_name[name]["facets"]["condition"]
            self.assertEqual(condition["state"], "unsupported")
            self.assertEqual(condition["basis"], "description_prose")

    def test_get_me_has_explicit_no_parameters(self):
        golden = load_golden()
        get_me = next(specimen for specimen in golden["specimens"] if specimen["name"] == "getMe")
        self.assertTrue(get_me["parameters"]["explicit_absence"])
        self.assertEqual(get_me["parameters"]["value"], [])
        self.assertEqual(get_me["fields"], [])

    def test_no_raw_description_field_is_retained(self):
        golden = load_golden()
        for specimen in golden["specimens"]:
            self.assertNotIn("description", specimen)
            for field in specimen["fields"]:
                self.assertNotIn("description", field)

    def test_field_source_lines_are_positive_and_ordered(self):
        golden = load_golden()
        for specimen in golden["specimens"]:
            previous = specimen["source_line"]
            for field in specimen["fields"]:
                self.assertGreater(field["source_line"], previous)
                previous = field["source_line"]


@unittest.skipUnless(
    HTML_PATH.exists() and TBA_PATH.exists() and GRAMIO_PATH.exists(),
    "pinned external inputs are not present in this checkout",
)
class PinnedInputTests(unittest.TestCase):
    def test_full_run_summary_and_provenance(self):
        golden = load_golden()
        source_verification = evidence.verify_source_lines(golden, HTML_PATH)
        self.assertTrue(source_verification["verified"])
        tba = json.loads(TBA_PATH.read_text(encoding="utf-8"))
        gramio = json.loads(GRAMIO_PATH.read_text(encoding="utf-8"))
        document = evidence.build_document(
            golden,
            tba,
            gramio,
            source_verification,
            {
                "html": evidence.sha256_path(HTML_PATH),
                "tba": evidence.sha256_path(TBA_PATH),
                "gramio": evidence.sha256_path(GRAMIO_PATH),
                "golden": evidence.sha256_path(GOLDEN_PATH),
            },
        )
        self.assertEqual(document["summary"]["specimens"], 5)
        self.assertEqual(document["summary"]["methods"], 3)
        self.assertEqual(document["summary"]["objects"], 2)
        self.assertEqual(document["summary"]["fields"], 36)
        self.assertEqual(document["summary"]["returns"], 3)
        self.assertEqual(document["summary"]["facet_states"]["error"], 0)
        self.assertEqual(document["summary"]["facet_states"]["unsupported"], 5)
        self.assertEqual(document["summary"]["comparisons"]["role_conflict"], 2)
        self.assertEqual(document["summary"]["diagnostics"], 7)
        codes = document["summary"]["diagnostics_by_code"]
        self.assertEqual(codes["literal_true_projected_as_default"], 2)
        self.assertEqual(codes["conditional_required_prose_unsupported"], 2)
        self.assertEqual(codes["prose_constraint_not_machine_readable"], 1)
        self.assertEqual(codes["one_sided_semantic_marker"], 2)
        self.assertEqual(document["decisions"]["refs"], ["B012", "B013"])
        self.assertIn("representation policy only", document["decisions"]["scope"])
        self.assertIn("author-self-reviewed", document["status"])
        for specimen in document["specimens"]:
            if "multipart" in specimen:
                self.assertEqual(
                    specimen["multipart"]["basis"],
                    "derived_no_file_parameters",
                )


if __name__ == "__main__":
    unittest.main()

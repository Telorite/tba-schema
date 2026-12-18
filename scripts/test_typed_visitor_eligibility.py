import json
import unittest

from typed_visitor_eligibility import FROZEN_IR, analyze


class TypedVisitorEligibilityTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.frozen = FROZEN_IR.read_bytes()

    def fields(self, union):
        report = analyze(self.frozen, union)
        self.assertFalse(report["migration_approved"])
        return {entry["field"]: entry for entry in report["fields"]}

    def test_inline_common_id_and_branch_local_location(self):
        rows = self.fields("InlineQueryResult")
        self.assertTrue(rows["id"]["pre_route_type_candidate"])
        self.assertEqual(len(rows["id"]["requires"]), 20)
        latitude = rows["latitude"]
        self.assertFalse(latitude["pre_route_type_candidate"])
        self.assertEqual(latitude["requires"], ["InlineQueryResultLocation", "InlineQueryResultVenue"])
        self.assertIn("InlineQueryResultArticle", latitude["not_declared"])
        self.assertEqual(latitude["undeclared_policy"], "unknown_ignored_or_forbidden")
        self.assertFalse(rows["type"]["pre_route_type_candidate"])
        self.assertIn("member_wire_types_differ", rows["type"]["blockers"])

    def test_nested_content_caption_and_coordinates(self):
        rows = self.fields("InputMessageContent")
        text = rows["message_text"]
        self.assertEqual(text["requires"], ["InputTextMessageContent"])
        self.assertIn("InputVenueMessageContent", text["not_declared"])
        self.assertFalse(text["pre_route_type_candidate"])
        self.assertIn("InputVenueMessageContent", rows["longitude"]["declared_in"])
        self.assertFalse(rows["longitude"]["pre_route_type_candidate"])

    def test_member_local_field_requires_dispatch_before_typing(self):
        # A normal optional field belongs to Article only. The schema
        # does not say whether another member ignores or rejects it.
        sample = {"objects": [
            {"name": "Result", "data": {"kind": "elements", "items": [
                {"kind": "reference", "name": "Article"},
                {"kind": "reference", "name": "Location"},
            ]}},
            {"name": "Article", "data": {"kind": "fields", "fields": [
                {"name": "subtitle", "required": False, "type": {"kind": "string"}},
            ]}},
            {"name": "Location", "data": {"kind": "fields", "fields": []}},
        ]}
        [field] = analyze(json.dumps(sample).encode(), "Result")["fields"]
        self.assertFalse(field["pre_route_type_candidate"])
        self.assertEqual(field["not_declared"], ["Location"])
        self.assertEqual(field["post_route_type_candidates"], ["Article"])
        self.assertEqual(field["requires"], [])
        self.assertEqual(field["optional"], ["Article"])
        self.assertEqual(field["undeclared_policy"], "unknown_ignored_or_forbidden")

    def test_reorder_preserves_analysis_not_source_digest(self):
        original = analyze(self.frozen, "InlineQueryResult")
        reordered = json.loads(self.frozen)
        reordered["objects"].reverse()
        for obj in reordered["objects"]:
            data = obj.get("data", obj)
            for key in ("items", "elements", "fields"):
                if key in data:
                    data[key].reverse()
        report = analyze(json.dumps(reordered).encode(), "InlineQueryResult")
        self.assertNotEqual(report.pop("ir_sha256"), original.pop("ir_sha256"))
        self.assertEqual(report, original)


if __name__ == "__main__":
    unittest.main()

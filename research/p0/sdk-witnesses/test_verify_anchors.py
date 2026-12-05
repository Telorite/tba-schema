#!/usr/bin/env python3
"""Tests for the P0-12 tracked-matrix verifier and clean-checkout behavior."""

from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
VERIFIER = HERE / "verify_anchors.py"
RESULT_REL = Path("research/results/sdk-witness-comparison-2026-12-04.json")
FIXTURE_REL = Path("research/p0/semantics/specimens.json")

sys.path.insert(0, str(HERE))
from verify_anchors import declaration_requiredness  # noqa: E402


def run_verifier(root: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(VERIFIER), "--root", str(root)],
        capture_output=True,
        text=True,
        check=False,
    )


class CleanCheckoutTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory(prefix="p012-clean-")
        self.root = Path(self.tmp.name)
        (self.root / RESULT_REL).parent.mkdir(parents=True)
        (self.root / FIXTURE_REL).parent.mkdir(parents=True)
        shutil.copy2(ROOT / RESULT_REL, self.root / RESULT_REL)
        shutil.copy2(ROOT / FIXTURE_REL, self.root / FIXTURE_REL)
        self.result_path = self.root / RESULT_REL

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def load_result(self) -> dict:
        return json.loads(self.result_path.read_text(encoding="utf-8"))

    def write_result(self, result: dict) -> None:
        self.result_path.write_text(
            json.dumps(result, indent=2, sort_keys=True, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )

    def test_clean_checkout_warns_and_passes(self) -> None:
        proc = run_verifier(self.root)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("warnings:", proc.stdout)
        self.assertIn("ignored input missing", proc.stdout)
        self.assertNotIn("errors:", proc.stdout)
        self.assertIn("result: OK", proc.stdout)

    def test_requiredness_substitution_is_rejected(self) -> None:
        result = self.load_result()
        result["field_matrix"]["docs"]["sendMessage.text"]["required"] = False
        for sdk in ("aiogram", "python-telegram-bot", "grammy", "telegraf"):
            result["field_matrix"]["observed"][sdk]["sendMessage.text"]["required"] = False
        self.write_result(result)

        proc = run_verifier(self.root)
        self.assertNotEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("docs sendMessage.text: requiredness differs from fixture", proc.stdout)

    def test_return_type_substitution_is_rejected(self) -> None:
        result = self.load_result()
        result["return_matrix"]["docs"]["getUpdates"]["type"] = "Array<Message>"
        self.write_result(result)

        proc = run_verifier(self.root)
        self.assertNotEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("docs return getUpdates: type differs from fixture", proc.stdout)

    def test_return_classifications_are_explicitly_manual(self) -> None:
        result = self.load_result()
        returns = result["return_matrix"]
        self.assertEqual(returns["classification_basis"], "manual_review")
        self.assertTrue(returns["classification_limitation"])
        for methods in returns["observed"].values():
            for entry in methods.values():
                self.assertEqual(entry["classification_basis"], "manual_review")

        proc = run_verifier(self.root)
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("manual_review (not semantically verified)", proc.stdout)
        self.assertIn("result: OK", proc.stdout)


class DeclarationRequirednessTest(unittest.TestCase):
    def test_python_required_and_optional(self) -> None:
        self.assertTrue(declaration_requiredness("aiogram", "text: str,"))
        self.assertFalse(declaration_requiredness("aiogram", "last_name: str | None = None,"))
        self.assertTrue(declaration_requiredness("python-telegram-bot", "chat_id: int | str,"))
        self.assertFalse(
            declaration_requiredness("python-telegram-bot", "parse_mode: ODVInput[str] = DEFAULT_NONE,")
        )

    def test_typescript_required_and_optional(self) -> None:
        self.assertTrue(declaration_requiredness("grammy", "text: string;"))
        self.assertFalse(declaration_requiredness("grammy", "last_name?: string;"))
        self.assertTrue(declaration_requiredness("telegraf", "chat_id: number | string;"))
        self.assertFalse(declaration_requiredness("telegraf", "offset?: number;"))


if __name__ == "__main__":
    unittest.main()

import json
from copy import deepcopy
from pathlib import Path
import unittest

from .logo_trial_report import compare


class LogoTrialTests(unittest.TestCase):
    def setUp(self):
        fixture = Path(__file__).resolve().parents[1] / "tests/fixtures/logo-trial.json"
        self.report = json.loads(fixture.read_text(encoding="utf-8"))
        self.trial = self.report["trial"]
        self.recovery = self.report["recovery"]

    def test_completed_transfers_do_not_establish_application_entry(self):
        expected = deepcopy(self.report)
        mcc = expected.pop("mcc")
        self.assertEqual(compare(self.trial, self.recovery), expected)
        self.assertIsNone(expected["application_entry"])
        self.assertIsNone(expected["bootloader_rejection"])
        self.assertEqual(self.trial["timing"]["stage"], "update")
        self.assertEqual(self.recovery["timing"]["stage"], "normal")
        self.assertEqual(expected["detached_difference_us"], 20721)
        for stage in ("trial", "recovery"):
            self.assertEqual(mcc[stage]["total_bytes"], 193412)
            self.assertEqual(mcc[stage]["poll_exit"], 5)
            record = expected[stage]
            request = record["mode_request"]
            self.assertEqual(request["phase"], "complete")
            self.assertEqual(request["completed_us"]-request["submitted_us"], record["duration_us"])

    def test_reused_session_or_incomplete_recovery_is_rejected(self):
        with self.assertRaises(ValueError):
            compare(self.recovery, self.recovery)
        self.recovery["timing"]["stage"] = "update"
        with self.assertRaises(ValueError):
            compare(self.trial, self.recovery)

    def test_truncated_sequence_is_rejected(self):
        self.trial["pairs"] -= 1
        with self.assertRaises(ValueError):
            compare(self.trial, self.recovery)

"""Capture checks for the failed RF 04 trial and official recovery."""
import json
import unittest

from tools import gpio_display_evidence as evidence


class DisplayTrialTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        fixture = evidence.trial.ROOT / "tests/fixtures/gpio-display-trial.json"
        cls.record = json.loads(fixture.read_bytes())

    def test_same_terminal_status_with_different_boot_results(self):
        data = self.record
        self.assertEqual(data["verified_modes"], ["normal", "update", "update", "normal"])
        self.assertEqual(data["diagnostic_mode_after_transfer"], "update")
        self.assertEqual(data["mode_after_recovery"], "normal")
        self.assertTrue(data["same_terminal_reply"])
        self.assertTrue(data["recovery_vs_stock"]["matching_stock_status_sequence"])
        self.assertIsNone(data["application_entered"])
        self.assertFalse(data["flash_contents_verified"])
        for stage, pairs in (("diagnostic", 47), ("recovery", 3023)):
            with self.subTest(stage=stage):
                capture = data[stage]
                self.assertEqual(capture["getstate"], [2])
                self.assertEqual(capture["leading_busy_idle_pairs"], pairs)
                self.assertEqual(capture["status_codes"], {"0": 2 * pairs + 1})
                self.assertEqual(capture["last_getstatus"]["reply_hex"], "000100000700")
                self.assertEqual(capture["total_replies"], 2 * pairs + 2)

    def test_trial_archive_and_logs_when_available(self):
        paths = [evidence.HUB, evidence.DIAGNOSTIC, evidence.RECOVERY,
                 evidence.trial.GPIO_DISPLAY.path]
        if not all(path.exists() for path in paths):
            self.skipTest("Private RF 04 files required for replay")
        self.assertEqual(evidence.inspect(), self.record)

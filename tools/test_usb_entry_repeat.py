"""Portable RF05 repeat evidence and optional replay of the private traces."""
import unittest

from tools import usb_entry_repeat as repeat
from tools.dfu_timing import fixture


class RepeatTests(unittest.TestCase):
    def test_paired_outcomes_preserve_unknowns(self):
        data = fixture("usb-entry-repeat")
        original = fixture("usb-entry-trial")
        self.assertEqual(data["package_sha256"], original["package"]["sha256"])
        self.assertEqual(data["verified_stages"], ["normal", "update", "update", "normal"])
        for name, previous, stage in (("trial", "diagnostic", "update"),
                                      ("recovery", "recovery", "normal")):
            run = data[name]
            reference = fixture("boot-enumeration")["control"]["profiles"][stage]
            self.assertEqual(run["reply_counts"], original[previous]["reply_counts"])
            self.assertEqual(run["timing"]["stage"], stage)
            self.assertTrue(run["controls"]["matches_manual_metadata"])
            self.assertEqual(run["controls"]["failed_controls"], [reference[1]])
            self.assertEqual(run["controls"]["control_count"], len(reference))
        self.assertFalse(data["live_marker_observed"])
        self.assertFalse(data["failed_identity_observed"])
        self.assertEqual(data["windows"]["shared_lab_removals"], 0)
        self.assertEqual(data["windows"]["osvc"]["rf05"], "no_key")
        for field in ("application_entry", "processor_reset", "bootloader_rejection"):
            self.assertIsNone(data[field])

    def test_unmatched_transaction_invalidates_comparison(self):
        bad = dict(control_metadata=dict(overflow=False, unmatched=1, controls=[]))
        with self.assertRaisesRegex(ValueError, "Incomplete control window"):
            repeat.compare_controls(bad, {})

    @unittest.skipUnless(repeat.HUB.exists() and repeat.TRIAL.exists() and repeat.RECOVERY.exists(),
                         "Private hub and paired USB logs are required")
    def test_saved_recordings_reproduce_report_without_live_windows_history(self):
        data = fixture("usb-entry-repeat")
        data.pop("windows")
        self.assertEqual(repeat.replay(), data)

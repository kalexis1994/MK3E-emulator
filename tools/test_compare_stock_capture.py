"""Portable checks for the two independently observed stock installs."""
import json
import unittest

from tools import compare_stock_capture as capture


class StockCaptureTests(unittest.TestCase):
    def test_stock_sequence_in_both_sessions(self):
        reference = json.loads(capture.REFERENCE.read_bytes())
        result = json.loads((capture.FIXTURES / "stock-capture-second-pc.json").read_bytes())
        self.assertNotEqual(result["status"]["trace_sha256"], reference["trace_sha256"])
        comparison = capture.compare_replies(result["status"], reference)
        self.assertEqual(comparison, result["comparison"])
        self.assertTrue(comparison["matching_stock_status_sequence"])
        self.assertEqual(result["verified_usb_modes"], ["normal", "update", "normal"])
        self.assertFalse(result["loader_handoff_verified"])
        self.assertFalse(result["flash_contents_verified"])

    def test_same_counts_without_the_order_are_insufficient(self):
        reference = json.loads(capture.REFERENCE.read_bytes())
        changed = dict(reference, leading_busy_idle_pairs=12)
        self.assertFalse(capture.compare_replies(changed, reference)["matching_stock_status_sequence"])

    def test_failed_trial_and_incomplete_reconnect(self):
        trial = json.loads((capture.FIXTURES / "entry-signal-trial.json").read_bytes())
        events = trial["events"]
        self.assertEqual(capture.verified_modes(events), ["normal", "update", "update", "normal"])
        self.assertEqual(capture.verified_modes(events[:8] + events[-1:])[-1], "update")
        with self.assertRaises(ValueError):
            capture.verified_modes(events[:-2] + events[-1:])
        with self.assertRaises(ValueError):
            capture.verified_modes(events[:-1])

    def test_local_replay(self):
        output = capture.FIXTURES.parents[1] / "out"
        status = output / "status-b04573b640bb/events.jsonl"
        hub = output / "boot-20261221T003353718573Z/events.jsonl"
        if not status.exists() or not hub.exists():
            self.skipTest("Private second-PC logs are required for regeneration")
        expected = json.loads((capture.FIXTURES / "stock-capture-second-pc.json").read_bytes())
        self.assertEqual(capture.compare(status, hub), expected)

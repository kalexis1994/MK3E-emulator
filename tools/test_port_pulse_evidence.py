"""Portable checks and a private replay for the RF 07 experiment."""
import json
import unittest

from tools import port_pulse_evidence as evidence
from tools.bank_display_trial import PORT_PULSE, ROOT
from tools.port_marker import inspect


class PortPulseTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.record = json.loads((ROOT / "tests/fixtures/port-pulse-trial.json").read_bytes())

    def test_distinguish_transfer_and_execution(self):
        record = self.record
        self.assertEqual(record["package"]["payload_sha256"], PORT_PULSE.digest)
        self.assertEqual(record["diagnostic"]["total_replies"], 30)
        self.assertEqual(record["recovery"]["total_replies"], 6048)
        self.assertTrue(record["same_final_reply"])
        self.assertEqual(record["port"]["verified_stages"], ["normal", "update", "update", "normal"])
        self.assertFalse(record["clocks_synchronized"])
        self.assertEqual(record["candidate_start_us"], [])
        self.assertIsNone(record["application_entered"])
        self.assertFalse(record["flash_contents_verified"])

    def test_both_intervals_use_port_timestamps(self):
        _, attempt, recovery = self.record["port"]["cycles"]
        for row, field, expected in [(attempt, "diagnostic_detached_us", 104494),
                                     (recovery, "recovery_detached_us", 125228)]:
            self.assertEqual(row["connected_us"] - row["detached_us"], expected)
            self.assertEqual(self.record[field], expected)

    def test_guest_timing(self):
        path = evidence.OUT / "port-pulse.json"
        if not path.exists():
            self.skipTest("Run port-pulse first")
        result = inspect(path, simulated=True)
        self.assertEqual(result["timing"], "modeled_systick_us")
        self.assertTrue(result["synthetic_match"])
        self.assertFalse(result["physical_marker_verified"])

    @unittest.skipUnless(evidence.EDGES.exists(), "Private physical session required")
    def test_replay(self):
        self.assertEqual(evidence.replay(), self.record)

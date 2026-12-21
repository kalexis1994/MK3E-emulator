"""Offline profile, static dispatch and synthetic metadata checks."""
from importlib.util import find_spec
import os
import unittest

from tools import mcc_driver_dispatch as audit, usb_activity_report as report
from tools.dfu_timing import fixture
from tools.test_keylab_status import packet
from tools.usb_activity_window import ActivityWindow, APP_MODE_LABEL, SETUP, TRIGGERS


class DriverEvidenceTests(unittest.TestCase):
    def test_old_logs_cannot_identify_the_request(self):
        data = fixture("mcc-driver-dispatch")
        self.assertEqual(data["profile"]["installed_protocol"], 2)
        self.assertEqual(data["default_timeout_ms"], 5000)
        self.assertEqual(data["predicted_label"], APP_MODE_LABEL)
        logs = fixture("entry-delay-activity")
        for label in ("diagnostic", "recovery"):
            result = audit.compare_capture(logs[label], data["default_timeout_ms"])
            self.assertEqual(result, data["captures"][label])
            self.assertFalse(result["request_identified"])
            self.assertIsNone(result["driver_timeout_expired"])
        self.assertIsNone(data["captures"]["diagnostic"]["matched_request_duration_us"])
        self.assertEqual(data["captures"]["recovery"]["matched_request_duration_us"], 500210)
        self.assertIsNone(data["application_entered"])

    def test_reject_unmatched_timing(self):
        recovery = fixture("entry-delay-activity")["recovery"]
        recovery["first_control"]["completed_us"] += 1
        with self.assertRaisesRegex(ValueError, "Inconsistent"):
            audit.compare_capture(recovery, 5000)

    @unittest.skipUnless(os.name == "nt" and audit.API.exists() and find_spec("capstone"),
                         "Requires local driver package and Capstone")
    def test_installed_profile_and_dispatch(self):
        self.assertEqual(audit.replay(), fixture("mcc-driver-dispatch"))


class PassiveClassificationTests(unittest.TestCase):
    def setUp(self):
        self.monitor = ActivityWindow("manifest")
        self.monitor.observe_status(0, bytes.fromhex(TRIGGERS["manifest"]))
        self.setup = SETUP.pack(0x21, 0xf3, 0, 0, 0)

    def observe(self, stamp, payload, token, completed=False, status=0):
        frame = packet(payload, completed=completed, token=token, status=status)[16:]
        self.monitor.observe_frame(stamp, frame, 3, 9)

    def read(self):
        events = [dict(event="GETSTATUS", reply_hex=TRIGGERS["manifest"], time_us=0),
                  dict(event="stopped", activity=self.monitor.result)]
        return report.window(events, "manifest")

    def test_exact_match_after_other_traffic_and_out_of_order_completion(self):
        self.observe(10, SETUP.pack(0x80, 6, 0x100, 0, 18), 1)
        self.observe(20, self.setup, 2)
        self.observe(40, b"", 2, completed=True)
        self.observe(55, b"", 1, completed=True)
        data = self.read()
        self.assertEqual(data["first_control"]["completed_us"], 55)
        self.assertEqual(data["app_mode_candidates"], [
            dict(request=APP_MODE_LABEL, submitted_us=20, completed_us=40,
                 family="class", direction="out", phase="complete")])
        data["app_mode_candidates"][0]["completed_us"] += 1
        with self.assertRaisesRegex(ValueError, "completion"):
            self.read()

    def test_ignore_near_matches_and_standard_detach(self):
        for index in range(SETUP.size):
            changed = bytearray(self.setup)
            changed[index] ^= 1
            self.observe(index, bytes(changed), index)
        self.observe(22, SETUP.pack(0x21, 0, 0, 0, 0), 22)
        self.assertEqual(self.read()["app_mode_candidates"], [])

    def test_failed_pending_and_reused_token(self):
        self.observe(1, self.setup, 11)
        first = self.read()["first_control"]
        self.assertNotIn("completed_us", first)
        with self.assertRaisesRegex(ValueError, "Ambiguous"):
            self.observe(2, self.setup, 11)
        self.observe(3, b"", 11, completed=True, status=1)
        self.assertEqual(first["phase"], "failed")
        self.observe(4, self.setup, 11)
        self.assertEqual(len(self.read()["app_mode_candidates"]), 2)

"""Offline restart and read sequence checks."""
import json
import unittest
from unittest.mock import Mock, patch

from tools import dfu_boot_reader as reader, dfu_boot_report as report


class BootReaderTests(unittest.TestCase):
    def wait(self, stages, baseline="update"):
        with patch.object(reader.time, "perf_counter", side_effect=[0, 0, .01, .01, .4, .4]), \
             patch.object(reader.time, "sleep"):
            reader.wait_for_update(Mock(side_effect=stages), 2, 1, baseline)

    def test_requires_same_update_address(self):
        for absent in ("disconnected", "unavailable"):
            sequence = [("update", 2), (absent, None)]
            self.wait(sequence + [("update", 2)])
            for wrong in (("normal", 2), ("update", 3), ("unrecognized", 2)):
                with self.assertRaises(ValueError):
                    self.wait(sequence + [wrong])

    def test_normal_requires_verified_restart(self):
        start = [("normal", 2), ("unavailable", None)]
        self.wait(start + [("update", 2)], "normal")
        for wrong in (("normal", 2), ("update", 3), ("unrecognized", 2)):
            with self.assertRaises(ValueError):
                self.wait(start + [wrong], "normal")
        with self.assertRaises(ValueError):
            self.wait([("normal", 2), ("update", 2)], "normal")

    def test_early_status_stops_on_incomplete_sequence_or_changed_state(self):
        normal = [dict(state=2)] * 3
        for last in ([dict(state=10)], normal[:2], normal[:2]+[dict(state=10)]):
            with patch.object(reader.time, "sleep"), \
                 patch.object(reader.idle, "read_sequence", side_effect=[normal, last]) as read:
                rows = reader.sample(None, None, lambda: True, early_status=True)
            self.assertEqual(len(rows), 2)
            self.assertTrue(all(call.kwargs["include_status"] for call in read.call_args_list))

    def test_no_reads_on_change(self):
        with patch.object(reader.idle, "read_sequence") as read:
            with self.assertRaises(ValueError):
                reader.sample(None, None, lambda: False)
            read.assert_not_called()

    def test_only_final_sample_requests_conditional_status(self):
        with patch.object(reader.time, "sleep"), \
             patch.object(reader.idle, "read_sequence", return_value=[dict(state=2)]) as read:
            rows = reader.sample(None, None, lambda: True)
        self.assertEqual([r["target_ms"] for r in rows], [0, 50, 250, 1000, 3000])
        self.assertEqual([r.kwargs["include_status"] for r in read.call_args_list], [False]*4 + [True])

    def test_stops_on_nonidle(self):
        with patch.object(reader.idle, "read_sequence", return_value=[dict(state=10)]) as read:
            rows = reader.sample(None, None, lambda: True)
        self.assertEqual(len(rows), 1)
        read.assert_called_once_with(None, None, include_status=False)


SESSION = reader.usb.OUT / "paired-c176ba9087c5"


class ObservationTests(unittest.TestCase):
    def setUp(self):
        path = reader.usb.ROOT / "tests/fixtures/dfu-boot-reads.json"
        self.data = json.loads(path.read_bytes())

    def test_relative_timestamps_and_steady_comparison(self):
        data = self.data
        self.assertTrue(report.compare(data, data["driver"])["all_states_idle"])
        self.assertTrue(data["matches_steady"])
        self.assertEqual(data["steady"]["samples"], data["driver"]["samples"])
        first = data["replies_after_profile"][0]
        self.assertEqual(first["end_us"] - first["start_us"], 2243)
        self.assertEqual(first["end_us"] + data["connect_to_profile_us"], 400179)
        self.assertIsNone(data["application_entered"])

    def test_incomplete_or_mismatched_capture(self):
        data = self.data
        driver = data["driver"]
        data["replies_after_profile"][0]["reply_hex"] = "01"
        with self.assertRaisesRegex(ValueError, "disagree"):
            report.compare(data, driver)
        driver["samples"].pop()
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            report.compare(data, driver)

    def test_keep_early_nonidle_evidence_without_follow_up(self):
        data = self.data
        row = data["driver"]["samples"][0]
        row["replies"][0].update(state=10, reply_hex="0a")
        observed = data["replies_after_profile"][0]
        observed.update(row["replies"][0])
        with self.assertRaisesRegex(ValueError, "nonidle"):
            report.compare(data, data["driver"])
        result = report.compare(dict(replies_after_profile=[observed]),
                                dict(profile="update", restart=True, samples=[row]))
        self.assertFalse(result["all_states_idle"])

    @unittest.skipUnless((SESSION / "result.json").exists(), "Private restart logs required")
    def test_private_replay(self):
        self.assertEqual(report.replay(SESSION), self.data)

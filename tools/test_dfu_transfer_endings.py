"""Portable checks for the manual observation and historical transfer endings."""
import unittest

from tools import dfu_boot_report, dfu_transfer_endings as endings
from tools.dfu_timing import fixture


class EarlyStatusTests(unittest.TestCase):
    def setUp(self):
        self.record = fixture("dfu-early-status")

    def test_wire_and_driver_agree(self):
        record = self.record
        self.assertEqual(record["baseline"], "normal")
        result = dfu_boot_report.compare(record, record["driver"])
        self.assertTrue(result["all_states_idle"])
        replies = result["replies_after_profile"]
        self.assertEqual([r["reply_hex"] for r in replies], ["02", "000000000200", "02"] * 5)
        self.assertEqual(record["connect_to_profile_us"] + replies[1]["end_us"], 595997)
        self.assertIsNone(record["application_entered"])

    def test_incomplete_or_extra_reads(self):
        record = self.record
        groups = record["driver"]["samples"]
        groups.pop()
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            dfu_boot_report.compare(record, record["driver"])
        groups[0]["replies"][1].update(reply_hex="000000000201", string_index=1)
        with self.assertRaisesRegex(ValueError, "follow-up"):
            dfu_boot_report.compare(record, record["driver"])

    def test_capture_ending_on_a_message_index(self):
        record = self.record
        groups = record["driver"]["samples"][:1]
        groups[0]["replies"].pop()
        groups[0]["replies"][1].update(reply_hex="000000000201", string_index=1)
        record["replies_after_profile"] = record["replies_after_profile"][:2]
        record["replies_after_profile"][1].update(groups[0]["replies"][1])
        dfu_boot_report.compare(record, dict(record["driver"], samples=groups))


class TransferEndingTests(unittest.TestCase):
    def test_same_replies_and_overlapping_times_with_different_outcomes(self):
        data = fixture("dfu-transfer-endings")
        result = endings.compare(data["transfers"])
        self.assertEqual(result, data["comparison"])
        self.assertEqual(result["getstatus_count"], 30569)
        self.assertEqual(result["distinct_endings"], 1)
        self.assertTrue(result["ranges_overlap"])
        self.assertIsNone(result["validation_passed"])
        self.assertIsNone(result["application_entered"])
        with self.assertRaisesRegex(ValueError, "source"):
            endings.compare(data["transfers"][:-1])

    def test_reject_unexpected_index_even_with_zero_status(self):
        rows = [dict(event="starting", calibration_only=False), dict(event="listening"),
                dict(event="calibrated"), dict(event="GETSTATE", time_us=2, duration_us=1,
                                               state=2, reply_hex="02")]
        for state, poll, index in [(4, 0, 1), (5, 0, 0), (7, 1, 0)]:
            rows.append(dict(event="GETSTATUS", time_us=state, duration_us=1, state=state,
                             reply_hex=bytes([0, poll, 0, 0, state, index]).hex(),
                             status=0, string_index=index, poll_ms=poll))
        rows.append(dict(event="stopped", replies=4, frames=8))
        with self.assertRaisesRegex(ValueError, "status fields"):
            endings.ending(rows)

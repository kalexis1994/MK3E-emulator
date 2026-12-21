"""Offline checks for status timing, public label capture and USB read scope."""
from dataclasses import replace
from io import BytesIO
import json
import struct
import unittest

from tools import dfu_timing, keylab_status
from tools.test_keylab_status import HEADER, packet


class TimingTests(unittest.TestCase):
    def test_nominal_and_fitted_models(self):
        anchors, pairs = dfu_timing.observations()
        analysis = dfu_timing.compare(anchors, pairs)
        self.assertEqual(analysis["stock_runs"], 7)
        self.assertEqual([r["pages"] for r in analysis["trials"]], [6, 6, 2, 3, 1])
        self.assertEqual(max(abs(r["prediction_error_us"]) for r in analysis["trials"]), 1794)
        best = min(analysis["paired_models"], key=lambda r: r["maximum_absolute_error_us"])
        self.assertEqual(best["unit_bytes"], 2048)
        self.assertFalse(analysis["prefix_changes_page_count"])
        self.assertIsNone(analysis["application_entered"])

    def test_duplicate_capture_cannot_inflate_counts(self):
        anchors, pairs = dfu_timing.observations()
        with self.assertRaises(ValueError):
            dfu_timing.compare([anchors[0], replace(anchors[1], digest=anchors[0].digest)], pairs)

    def test_wrong_peak_or_length_fails(self):
        sample = dfu_timing.fixture("stock-status-1.2.1")
        with self.assertRaises(ValueError):
            dfu_timing.checked_capture("bad", 64, sample)
        sample["longest_getstatus"]["ordinal"] = 2
        with self.assertRaises(ValueError):
            dfu_timing.checked_capture("bad", 193348, sample)


def label(index, name):
    content = name.encode("utf-16-le")
    return (packet(struct.pack("<BBHHH", 128, 6, 0x300 + index, 0x409, 256))
            + packet(bytes((len(content) + 2, 3)) + content, completed=True))


class PublicReadTests(unittest.TestCase):
    def setUp(self):
        self.sequence = (label(1, "Arturia") + label(2, "Keylab Essential 3 DFU") + label(6, "MCU Flash"))

    def decode(self, data, **kwargs):
        return list(keylab_status.replies(BytesIO(HEADER + data), 3, 9, **kwargs))

    def test_distinct_labels_without_saving_content(self):
        rows = self.decode(self.sequence + label(3, "private"), public_reads=True, verified_update=True)
        self.assertEqual([r["returned"] for r in rows[:-1]], [16, 46, 20])
        self.assertEqual(rows[-1], dict(event="labels_checked", count=3))
        self.assertNotIn("private", json.dumps(rows))

    def test_cannot_calibrate_a_status_capture_or_unknown_port(self):
        for options in (dict(verified_update=True), dict(public_reads=True)):
            with self.assertRaises(ValueError):
                self.decode(self.sequence, **options)

    def test_language_reply_cannot_replace_missing_labels(self):
        language = (packet(struct.pack("<BBHHH", 128, 6, 0x300, 0, 255))
                    + packet(bytes.fromhex("04030904"), completed=True))
        with self.assertRaisesRegex(ValueError, "Missing verified public labels"):
            self.decode(language, public_reads=True, verified_update=True)

    def test_live_rounds_match_update_profile(self):
        fixture = dfu_timing.fixture("dfu-public-reads")
        profile = dfu_timing.fixture("physical-update-usb")
        readback, events = fixture["readback"], fixture["events"]
        self.assertEqual(readback["stage"], "update")
        self.assertEqual(readback["languages"], [0x409])
        self.assertEqual(readback["interface_label"], profile["interface_label"])
        self.assertTrue(readback["driver"]["configuration_matches"])
        self.assertTrue(readback["driver"]["labels_match"])
        self.assertEqual(fixture["identical_reads"], 2)
        self.assertEqual([row["event"] for row in events[:3]], ["starting", "public_reads", "listening"])
        self.assertEqual(events[-2:], [dict(event="labels_checked", count=3),
                                      dict(event="stopped", replies=6, frames=12)])
        labels = [(profile["device"][14], "manufacturer"), (profile["device"][15], "product"),
                  (profile["configuration"][17], "interface_label")]
        expected = [(0x300 + index, 2 + len(readback[key].encode("utf-16-le"))) for index, key in labels]
        self.assertEqual([(r["value"], r["returned"]) for r in events[3:-2]], expected * 2)
        for row in events[3:-2]:
            self.assertEqual((row["event"], row["requested"]), ("descriptor", 256))
            self.assertTrue(0 < row["duration_us"] <= row["time_us"])

    def test_missing_label_and_wrong_prefix(self):
        for data in (label(1, "Arturia") * 3, self.sequence + label(1, "Brturia")):
            with self.assertRaises(ValueError):
                self.decode(data, public_reads=True, verified_update=True)

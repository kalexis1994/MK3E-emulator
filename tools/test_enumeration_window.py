"""Offline tests of EP0 capture and the post-DFU comparison."""
from io import BytesIO
import json
import unittest

from tools import boot_enumeration_report as report
from tools.dfu_timing import FIXTURES, fixture
from tools.keylab_status import replies
from tools.test_keylab_status import HEADER, CALIBRATE, packet
from tools.usb_activity_window import ActivityWindow, EnumerationWindow, MAX_EVENTS

PRIVATE_PAIR = FIXTURES.parents[1] / "out/paired-2badfb66e616"


class ControlWindowTests(unittest.TestCase):
    def test_manifest_also_preserves_the_qualifier_stall(self):
        window = ActivityWindow("manifest")
        window.observe_status(500, bytes.fromhex("000100000700"))
        window.observe_frame(510, packet(bytes.fromhex("80 06 00 06 00 00 0a 00"))[16:], 3, 9)
        window.observe_frame(520, packet(b"", completed=True, status=0xc0000004)[16:], 3, 9)
        self.assertEqual(window.result["control_metadata"]["controls"], [
            dict(request="qualifier", direction="in", submitted_us=10, completed_us=20,
                 requested=10, returned=0, usb_status=report.STALL)])

    def test_serial_payload_and_identifiers_are_not_recorded(self):
        window = EnumerationWindow()
        data = HEADER + CALIBRATE + packet(bytes.fromhex("80 06 03 03 09 04 ff 00"))
        data += packet(b"private!", completed=True)
        list(replies(BytesIO(data), 3, 9, origin_us=1000000, activity=window))
        first, second = window.result["controls"]
        self.assertEqual(first["request"], "languages")
        self.assertEqual(second["request"], "string")
        self.assertEqual(second["returned"], 8)
        self.assertNotIn("private", json.dumps(window.result))
        self.assertNotIn("token", second)
        self.assertFalse(window.pending)

    def test_failed_completion_is_matched_by_token(self):
        window = EnumerationWindow()
        for t, data in enumerate([packet(bytes.fromhex("80 06 ee 03 00 00 12 00")),
                                  packet(b"", token=83, completed=True),
                                  packet(b"", completed=True, status=0xc0000004)]):
            window.observe_frame(t, data[16:], 3, 9)
        self.assertEqual(window.result["unmatched"], 1)
        self.assertEqual(window.result["controls"], [
            dict(request="os_string", direction="in", submitted_us=0, completed_us=2,
                 requested=18, returned=0, usb_status="0xc0000004")])

    def test_bounds_and_wrong_device(self):
        window = EnumerationWindow()
        setup = bytes.fromhex("80 06 00 01 00 00 12 00")
        with self.assertRaises(ValueError):
            window.observe_frame(10, packet(setup)[16:], 3, 8)
        for i in range(MAX_EVENTS + 1):
            window.observe_frame(i, packet(setup, token=i)[16:], 3, 9)
        self.assertTrue(window.result["overflow"])
        self.assertEqual(len(window.result["controls"]), MAX_EVENTS)


class BootComparisonTests(unittest.TestCase):
    def test_historical_match_preserves_uncertainty(self):
        data = fixture("boot-enumeration")
        result = report.compare(data["control"], data["history"])
        self.assertEqual(result, data["comparison"])
        self.assertEqual(result["matching_sequences"], 5)
        for key in ("historical_failed_request_identity", "application_entry", "bootloader_rejected"):
            self.assertIsNone(result[key])

    def test_different_failure_or_missing_language_cannot_match(self):
        for key, positions in [("failed_positions", [1]), ("language_positions", [])]:
            data = fixture("boot-enumeration")
            data["history"]["logo"][key] = positions
            with self.assertRaisesRegex(ValueError, "Legacy sequence differs"):
                report.compare(data["control"], data["history"])

    @unittest.skipUnless((PRIVATE_PAIR / "result.json").exists(), "Private logs required")
    def test_replay_matches_public_fixture(self):
        self.assertEqual(report.replay(PRIVATE_PAIR), fixture("boot-enumeration"))

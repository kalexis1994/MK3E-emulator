"""Regression tests for the DLL transition model. No connection to a keyboard."""
from importlib.util import find_spec
import unittest
from unittest.mock import patch

from tools import mcc_manifest_timing as timing
from tools.dfu_timing import fixture
from tools.mcc_transition_path import transition_path


class TransitionTimingTests(unittest.TestCase):
    def test_rounding_matches_compiled_arithmetic(self):
        for increment in (1, 9999, 10000, 10001, 156250, 156251, 160000, 160001, 10000000):
            tick = ((increment + 9999) * 0xD1B71759) >> 45
            for delay in (0, 1, 15, 16, 17, 100, 200, 1000, 0xFFFFFF):
                adjusted = delay - 1 + tick
                self.assertEqual(timing.rounded_sleep_ms(delay, increment), adjusted - adjusted % tick)
        self.assertEqual(timing.rounded_sleep_ms(1, 156250), 16)
        with self.assertRaises(ValueError):
            timing.rounded_sleep_ms(1, 0)

    def test_descriptor_changes_the_action(self):
        reply = bytes.fromhex("000100000700")
        self.assertEqual(timing.terminal_action(reply, 11)["next_action"], "return_from_download")
        self.assertEqual(timing.terminal_action(reply, 15)["next_action"], "poll_status")
        self.assertEqual(timing.terminal_action(bytes.fromhex("000102030700"), 11)["poll_ms"], 0x30201)
        for bad in ("000100000a00", "010100000700", "00010000"):
            with self.assertRaisesRegex(ValueError, "state 7"):
                timing.terminal_action(bytes.fromhex(bad), 11)

    def test_same_model_and_different_profiles(self):
        data = fixture("mcc-manifest-timing")
        record = fixture("entry-delay-activity")
        config = fixture("physical-update-usb")["configuration"]
        self.assertEqual(timing.compare(record, config, 156250), data["timing"])
        rf, stock = (data["timing"]["captures"][k] for k in ("diagnostic", "recovery"))
        self.assertEqual([rf["profile"], stock["profile"]], ["update", "normal"])
        self.assertEqual([rf["submit_to_disconnect_us"], stock["submit_to_disconnect_us"]], [499119, 500038])
        self.assertFalse(data["timing"]["increment_observed_during_update"])
        self.assertIsNone(data["path"]["application_entered"])
        self.assertIsNone(data["half_second_cause"])
        self.assertIsNone(data["bootloader_rejected"])
        for run in (rf, stock):
            self.assertIsNone(run["matched_mode_change"])
            self.assertIsNone(run["observed_sleep_us"])
        record["diagnostic"]["submit_us"] += 1
        with self.assertRaisesRegex(ValueError, "Inconsistent"):
            timing.compare(record, config, 156250)


@unittest.skipUnless(timing.MCC.exists() and timing.API.exists() and find_spec("capstone"),
                     "Requires pinned host files and Capstone")
class LocalAuditTests(unittest.TestCase):
    def test_pinned_dll_replay(self):
        self.assertEqual(timing.replay(), fixture("mcc-manifest-timing"))

    def test_detect_unexpected_mode_check(self):
        host = timing.HostImage(timing.MCC, timing.MCC_HASH)
        api = timing.HostImage(timing.API, timing.API_HASH)
        with patch("tools.mcc_transition_path.Routine.calls", autospec=True) as calls:
            calls.side_effect = [[0x12B1F, 0x13047], [0x12A91, 0x12B5E], [0x1308C]]
            with self.assertRaisesRegex(ValueError, "Mode check after app"):
                transition_path(host, api)

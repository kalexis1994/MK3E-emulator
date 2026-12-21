"""Synthetic USBPcap records for bounded metadata and clock alignment."""
from io import BytesIO
import unittest

from tools import usb_activity_report as report, usb_reconnect_phases as phases
from tools.dfu_timing import fixture
from tools.test_port_edges import port, session
from tools.keylab_status import replies
from tools.test_keylab_status import HEADER, CALIBRATE, packet, setup
from tools.usb_activity_window import ActivityWindow, MAX_EVENTS, LIMIT_US


class ActivityTests(unittest.TestCase):
    def test_only_metadata_after_selected_trigger(self):
        activity = ActivityWindow("manifest")
        data = HEADER + CALIBRATE + setup(3, 6) + packet(bytes.fromhex("000100000700"), completed=True)
        follow_up = bytearray(packet(b"private", completed=True, status=1))
        follow_up[4:8] = (785).to_bytes(4, "little")
        rows = list(replies(BytesIO(data + follow_up), 3, 9, origin_us=1000000, activity=activity))
        self.assertEqual(rows[-1]["state"], 7)
        self.assertEqual(activity.result["origin_us"], 500)
        self.assertEqual(activity.result["frames"], [dict(offset_us=285, phase="failed", control_ep0=True)])

    def test_limits_and_address(self):
        activity = ActivityWindow("idle")
        activity.observe_status(0, bytes.fromhex("000100000700"))
        self.assertIsNone(activity.result["origin_us"])
        activity.observe_status(10, bytes.fromhex("000000000200"))
        frame = packet(b"")[16:]
        with self.assertRaises(ValueError):
            activity.observe_frame(15, frame, 3, 10)
        activity.observe_frame(LIMIT_US+11, frame, 3, 9)
        self.assertFalse(activity.result["frames"])
        for t in range(MAX_EVENTS+1):
            activity.observe_frame(t+10, frame, 3, 9)
        self.assertTrue(activity.result["overflow"])
        self.assertEqual(len(activity.result["frames"]), MAX_EVENTS)
        with self.assertRaises(ValueError):
            report.window([dict(activity=activity.result)], "idle")

    def test_classification_keeps_uncertain_boundaries(self):
        timing = dict(manifest_to_disconnect_us=500, detached_us=100, connect_to_profile_us=320)
        frames = [dict(offset_us=t) for t in (300, 499, 550, 600, 800, 921, 945)]
        result = report.classify_frames(frames, timing, 2)
        self.assertEqual([len(group) for group in result.values()], [1, 1, 1, 1, 3])

    def test_paired_transfer_can_locate_failed_completion(self):
        meta = dict(clock="system-relative-us", max_skew_us=4, errors=[])
        edges = session([port(False, 500000), port(True, 605000),
                         dict(event="enumerating", time=705000),
                         dict(event="enumerated", time=900000, success=True),
                         dict(event="profile", stage="update", time=920000)])
        edges[2]["stage"] = "update"
        rows = [dict(event="starting", calibration_only=False), dict(event="listening"),
                dict(event="calibrated"), dict(event="GETSTATE", time_us=10, duration_us=2,
                                               state=2, reply_hex="02")]
        for state, poll in ((4, 0), (5, 0), (7, 1)):
            rows.append(dict(event="GETSTATUS", time_us=state*10, duration_us=2, state=state,
                             reply_hex=bytes([0, poll, 0, 0, state, 0]).hex(),
                             status=0, string_index=0, poll_ms=poll))
        frames = [dict(offset_us=t, phase=phase, control_ep0=True)
                  for t, phase in [(8000, "failed"), (925930, "submit"), (926930, "complete")]]
        activity = dict(origin_us=70, limit_us=LIMIT_US, trigger="manifest", overflow=False, frames=frames)
        rows.extend([dict(event="language", time_us=927000, duration_us=1000),
                     dict(event="stopped", replies=5, frames=16, activity=activity)])
        result = report.transfer_activity(meta, edges, rows)
        self.assertEqual(result["activity"]["before_disconnect"], frames[:1])
        self.assertEqual(result["activity"]["profiled"], frames[1:])
        self.assertIsNone(result["processor_reset"])
        frames.pop()
        with self.assertRaisesRegex(ValueError, "language exchange"):
            report.transfer_activity(meta, edges, rows)

    def test_real_idle_fixture(self):
        data = fixture("usb-idle-window")
        self.assertEqual([f["offset_us"] for f in data["activity"]], [73, 2998])
        self.assertIsNone(data["application_entered"])

    def test_hub_changes_are_common_to_all_fifteen_boots(self):
        data = fixture("usb-reconnect-phases")
        result = phases.compare(data["sessions"])
        self.assertEqual(result, data["comparison"])
        self.assertEqual(result["manual_boots"], 8)
        self.assertEqual(result["transfer_boots"], 7)
        self.assertEqual(result["stock_minus_rf_disconnected_us"], [20734, 20745, 20825])
        self.assertIsNone(result["processor_reset"])
        data["sessions"][0]["boots"][0]["reset_changes_us"][0] = -1
        with self.assertRaisesRegex(ValueError, "pattern"):
            phases.compare(data["sessions"])

    def test_disconnected_duration_separates_the_five_synchronized_transfers(self):
        data = fixture("usb-reconnect-phases")
        timing = phases.compare(data["sessions"])["synchronized"]
        before = timing["state_7_to_disconnect_us"]
        self.assertLess(before["normal"][0], before["update"][0])
        self.assertGreater(before["normal"][1], before["update"][1])
        self.assertEqual(timing["shortest_normal_minus_longest_update_us"], 20742)
        self.assertFalse(timing["timing_alone_identifies_request"])
        self.assertIsNone(timing["cause_of_difference"])
        data["sessions"][-1]["boots"][0]["disconnected_us"] += 1
        with self.assertRaisesRegex(ValueError, "Inconsistent hub timeline"):
            phases.compare(data["sessions"])

    @unittest.skipUnless((phases.OUT / "paired-27bdcad7eb5d/result.json").exists(), "Private logs required")
    def test_replay_observations(self):
        result = report.paired.replay(phases.OUT / "paired-27bdcad7eb5d", analyze=report.idle_calibration)
        self.assertEqual(result, fixture("usb-idle-window"))
        self.assertEqual(phases.replay(), fixture("usb-reconnect-phases"))

    def test_old_logs_are_not_evidence_of_silence(self):
        with self.assertRaisesRegex(ValueError, "Missing"):
            report.window([dict(event="stopped")], "manifest")

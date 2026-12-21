"""DFU tail evidence, paired clocks and synthetic single-transfer timing."""
from io import BytesIO
import unittest

from tools import dfu_tail, dfu_timing, keylab_port_edges, keylab_status, paired_usb_report
from tools.test_keylab_status import CALIBRATE, HEADER
from tools.test_port_edges import device, port, session

FOLDER = dfu_tail.ROOT / "out/paired-2b3c0ee19c54"


class TailTests(unittest.TestCase):
    def setUp(self):
        record = dfu_timing.fixture("dfu-tail")
        self.boots = record["calibration"]["boots"]
        self.history = record["transfers"]
        self.analysis = record["analysis"]

    def test_historical_intervals_are_estimates_only(self):
        result = dfu_tail.compare(self.boots, self.history)
        self.assertEqual(result, self.analysis)
        self.assertEqual(result["max_language_gap_difference_us"], 14)
        self.assertEqual([r["remaining_us"] for r in result["rf07"]], [523648, 522980])
        self.assertFalse(result["historical_clocks_synchronized"])
        self.assertIsNone(result["application_entered"])

    def test_missing_or_inconsistent_evidence(self):
        with self.assertRaises(ValueError):
            dfu_tail.compare(self.boots, self.history[:-1])
        self.history[0]["after_manifest_us"].pop()
        with self.assertRaises(ValueError):
            dfu_tail.compare(self.boots, self.history)

    @unittest.skipUnless((FOLDER / "result.json").exists(), "Private paired calibration required")
    def test_local_evidence_replay(self):
        self.assertEqual(dfu_tail.replay(FOLDER), dfu_timing.fixture("dfu-tail"))

    def test_paired_observer_uses_shared_origin_and_update_baseline(self):
        rows = []
        observer = keylab_port_edges.PortMonitor(4, rows.append, baseline="update")
        observer.event(6, 2, device(), 2)
        observer.event(6, 2, device(descriptor=keylab_port_edges.UPDATE), 5)
        self.assertEqual(rows, [dict(event="bound", stage="update", time=5)])
        packets = keylab_status.replies(BytesIO(HEADER + CALIBRATE), 3, 9, origin_us=999900)
        self.assertEqual(list(packets), [dict(event="language", time_us=600, duration_us=400)])


class DirectTimingTests(unittest.TestCase):
    def setUp(self):
        self.metadata = dict(clock="system-relative-us", max_skew_us=10, errors=[])
        self.edges = session([port(False, 500), port(True, 600),
                              dict(event="enumerating", time=700),
                              dict(event="enumerated", time=800, success=True),
                              dict(event="profile", stage="update", time=850)])
        self.edges[2]["stage"] = "update"
        self.usb = [dict(event="starting", calibration_only=False), dict(event="listening"),
                    dict(event="calibrated", source="DFU state on verified update port"),
                    dict(event="GETSTATE", time_us=10, duration_us=4, reply_hex="02", state=2)]
        for index, state in enumerate((4, 5, 7)):
            poll = int(state == 7)
            self.usb.append(dict(event="GETSTATUS", time_us=100*(index+1), duration_us=10,
                                 reply_hex=bytes([0, poll, 0, 0, state, 0]).hex(),
                                 state=state, poll_ms=poll, status=0, string_index=0))
        self.usb.extend([dict(event="language", time_us=880, duration_us=10),
                         dict(event="stopped", frames=10, replies=5)])

    def analyze(self):
        return paired_usb_report.transfer(self.metadata, self.edges, self.usb)

    def test_single_transfer(self):
        result = self.analyze()
        self.assertEqual(result["manifest_to_disconnect_us"], 200)
        self.assertEqual(result["profile_to_language_us"], 30)
        self.assertIsNone(result["application_entered"])

    def test_misaligned_and_lossy_clocks(self):
        for row, key, value in [(self.metadata, "max_skew_us", 6000), (self.edges[-1], "events_lost", 1),
                                (self.edges[3], "time", 299), (self.usb[-2], "time_us", 855)]:
            old = row[key]
            row[key] = value
            with self.assertRaises(ValueError):
                self.analyze()
            row[key] = old

    def test_old_language_events_are_required_for_tail(self):
        self.usb[-2] = dict(event="calibrated", time_us=880)
        self.usb[-1]["replies"] -= 1
        self.assertEqual(dfu_tail.tail(self.usb), [580])
        self.usb[-2]["time_us"] = 299
        with self.assertRaises(ValueError):
            dfu_tail.tail(self.usb)

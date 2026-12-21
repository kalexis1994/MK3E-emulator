"""USBHUB3 parsing, signal rejection and optional private replay."""
import ctypes as c
import json
from pathlib import Path
import struct
import unittest

from tools import keylab_port_edges as edges, port_edge_report as report, port_marker as marker
from tools.usb_entry_marker import DEVICE as RF05_DEVICE

ROOT = Path(__file__).resolve().parents[1]
EDGES = ROOT / "out/edges-2faefa93082f/events.jsonl"
HUB = ROOT / "out/boot-20261221T011338473053Z/events.jsonl"
FIXTURE = ROOT / "tests/fixtures/usb-port-calibration.json"


def device(hub=7, port=4, descriptor=edges.NORMAL):
    strings = "test-name\0private-path\0".encode("utf-16-le")
    return struct.pack("<QQI", hub, 11, port) + strings + descriptor


def port(connected, stamp, changed=True):
    return dict(event="port", connected=connected, changed=changed, time=stamp)


def session(events):
    return [dict(event="starting", time_unit="us"), dict(event="ready"),
            dict(event="bound", time=0, stage="normal"), *events,
            dict(event="stopped", errors=[], code=0, short=0, events_lost=0, realtime_buffers_lost=0)]


class PortEdgeTests(unittest.TestCase):
    def setUp(self):
        self.log = []
        self.monitor = edges.PortMonitor(4, self.log.append)

    def emit(self, event, data, version=0):
        buf = c.create_string_buffer(data)
        self.monitor.receive(event, version, c.addressof(buf), len(data), 5)

    def test_bind_one_device_and_follow_its_hub_across_addresses(self):
        self.emit(6, device(port=3), 2)
        self.emit(6, device(descriptor=edges.UPDATE), 2)
        self.emit(6, device()[:-1], 2)
        self.assertFalse(self.log)
        self.emit(6, device(), 2)
        self.emit(100, struct.pack("<QIHH", 5, 4, 1, 1))
        self.emit(100, struct.pack("<QIHH", 7, 6, 1, 1))
        self.emit(100, struct.pack("<QIHH", 7, 4, 1, 1))
        self.emit(60, struct.pack("<QI", 7, 4))
        self.emit(61, struct.pack("<QQII", 7, 19, 4, 0))
        self.emit(43, device(descriptor=edges.UPDATE), 2)
        self.assertEqual([e["event"] for e in self.log],
                         ["bound", "port", "enumerating", "enumerated", "profile"])
        self.assertEqual(self.log[-1]["stage"], "update")
        self.assertNotIn("private-path", str(self.log))
        self.assertTrue(self.log[1]["connected"] and self.log[1]["changed"])

    def test_duplicate_device_and_malformed_event_fail_closed(self):
        self.emit(6, device(), 2)
        self.emit(100, struct.pack("<QI", 7, 4))
        self.assertEqual(self.monitor.bad, 1)
        self.emit(6, device(hub=8), 2)
        self.assertFalse(self.monitor.health()["bound"])
        self.assertEqual(self.log[-1]["event"], "error")

    def test_failure_identity_requires_a_device_link_to_the_bound_hub(self):
        self.emit(6, device(), 2)
        for order in [(197, 61), (61, 197)]:
            self.emit(60, struct.pack("<QI", 7, 4))
            for event in order:
                if event == 61:
                    self.emit(61, struct.pack("<QQII", 7, 83941, 4, 1))
                else:
                    self.emit(197, struct.pack("<QIHHHIIII", 83941, 0, 0x1209, 1, 5, 1, 2, 3, 4))
            self.assertEqual(self.log[-1], dict(event="failed_enumeration_identity",
                                               candidate="rf05_candidate", time=5))
        self.assertNotIn("83941", str(self.log))
        self.assertEqual(edges.device_stage(device(descriptor=RF05_DEVICE)), "rf05_candidate")

    def test_ambiguous_unlinked_and_stale_failures_never_identify_the_guest(self):
        self.emit(6, device(), 2)
        for problem in ("wrong_hub", "wrong_port", "wrong_device", "success", "changed",
                        "truncated", "unknown_version", "conflicting"):
            self.emit(60, struct.pack("<QI", 7, 4))
            prefix = struct.pack("<QIHHHIIII", 19, 0, 0x1209, 1, 5, 1, 2, 3,
                                 5 if problem == "wrong_port" else 4)
            self.emit(197, prefix[:-1] if problem == "truncated" else prefix,
                      int(problem == "unknown_version"))
            if problem == "changed":
                self.emit(100, struct.pack("<QIHH", 7, 4, 0, 1))
            if problem == "conflicting":
                self.emit(197, struct.pack("<QIHHHIIII", 19, 0, 0x1c75, 0x028c, 0x0200, 1, 2, 3, 4))
            self.emit(61, struct.pack("<QQII", 8 if problem == "wrong_hub" else 7,
                                      17 if problem == "wrong_device" else 19, 4, int(problem != "success")))
        self.assertNotIn("failed_enumeration_identity", str(self.log))

    def test_calibration_checks_two_independent_sources(self):
        events = [port(False, 1), port(True, 50), port(True, 60, False),
                  dict(event="enumerating", time=100), dict(event="enumerated", time=200, success=True),
                  dict(event="profile", stage="normal", time=300)]
        normal = [dict(event="transition", stage="normal"),
                  dict(event="verified", stage="normal", configuration_bytes=215)]
        hub = [*normal, dict(event="transition", stage="unavailable"), *normal,
               dict(event="stopped", verification_errors=0)]
        data = session(events)
        result = report.calibration(data, hub)
        self.assertEqual(result["cycles"][0]["profile_us"], 250)
        self.assertIsNone(result["application_entered"])
        with self.assertRaises(ValueError):
            report.calibration(data, hub[:-2] + hub[-1:])
        with self.assertRaises(ValueError):
            report.calibration(data[:-1], hub)
        data[-1]["events_lost"] = 1
        with self.assertRaises(ValueError):
            report.calibration(data, hub)

    @unittest.skipUnless(EDGES.exists() and HUB.exists(), "Private calibration logs absent")
    def test_real_calibration(self):
        self.assertEqual(report.report(EDGES, HUB), json.loads(FIXTURE.read_bytes()))
        self.assertEqual(marker.inspect(EDGES)["candidate_start_us"], [])


class MarkerTests(unittest.TestCase):
    def setUp(self):
        self.pulses = [port(i % 2 == 0, t) for i, t in enumerate(
            (10000, 40000, 290000, 350000, 700000, 730000, 980000, 1010000, 1360000, 1420000))]

    def test_jitter_and_duplicate_status_samples(self):
        self.pulses[1]["time"] += 2000
        self.pulses.insert(1, port(True, 10020, False))
        self.assertEqual(marker.candidate_windows([port(False, 0), *self.pulses]), [10000])
        self.assertFalse(marker.candidate_windows(self.pulses))

    def test_reject_missing_edge_reset_retry_and_regular_reconnects(self):
        for i in range(len(self.pulses)):
            self.assertFalse(marker.matches(self.pulses[:i] + self.pulses[i+1:]))
        for event in [dict(event="enumerating"), dict(event="descriptor_error"),
                      dict(port(True, 10020, False), reset_changed=True)]:
            self.assertFalse(marker.matches(self.pulses[:1] + [event] + self.pulses[1:]))
        self.assertFalse(marker.matches([port(i % 2 == 0, i * 50000) for i in range(10)]))

    def test_modeled_trace_is_not_hardware_evidence(self):
        path = ROOT / "out/port-study/native-lcd.json"
        if not path.exists():
            self.skipTest("Run native-lcd --output out/port-study first")
        result = marker.inspect(path, simulated=True)
        self.assertTrue(result["synthetic_match"])
        self.assertFalse(result["physical_marker_verified"])
        self.assertIsNone(result["application_entered"])

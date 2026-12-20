"""Offline synthetic and local USBPcap observations. No hardware handles."""
from io import BytesIO
import json
from pathlib import Path
import struct
import unittest
from tools.keylab_status import replies
from tools.keylab_status_report import report, summarize

HEADER = struct.pack("<IHHIIII", 0xa1b2c3d4, 2, 4, 0, 0, 36, 249)


def packet(payload, *, completed=False, token=41, device=9, status=0):
    body = struct.pack("<HQIHBHHBBIB", 28, token, status, 0, int(completed),
                       3, device, 128 if completed else 0, 2, len(payload), 3 if completed else 0)
    data = body + payload
    return struct.pack("<IIII", 1, 500 if completed else 100, min(36, len(data)), len(data)) + data[:36]


def setup(req, size):
    return packet(struct.pack("<BBHHH", 161, req, 0, 0, size))


CALIBRATE = (packet(bytes.fromhex("80 06 00 03 00 00 ff 00")) +
             packet(bytes.fromhex("04 03 09 04"), completed=True))


class ResponseTests(unittest.TestCase):
    def decode(self, payload):
        return list(replies(BytesIO(HEADER + payload), 3, 9))

    def test_only_matching_responses(self):
        result = self.decode(CALIBRATE + setup(5, 1) + packet(b"\x02", completed=True)
                             + setup(3, 6) + packet(bytes.fromhex("00 01 02 00 05 00"), completed=True))
        self.assertEqual(result[0], {"event": "calibrated", "time_us": 400})
        self.assertEqual(result[1]["state"], 2)
        self.assertEqual(result[2]["poll_ms"], 513)
        self.assertEqual(result[2]["state"], 5)
        self.assertEqual(result[2]["duration_us"], 400)
        self.assertEqual(result[2]["reply_hex"], "000102000500")

    def test_unrelated_data_never_exported(self):
        other = packet(bytes.fromhex("80 06 03 03 00 00 04 00")) + packet(b"abcd", completed=True)
        self.assertEqual(self.decode(CALIBRATE + other + packet(bytes(72))), self.decode(CALIBRATE))

    def test_offline_session_integrity(self):
        rows = [{"event": "starting", "calibration_only": False}, {"event": "listening"},
                {"event": "calibrated"},
                {"event": "GETSTATE", "time_us": 5, "duration_us": 2, "reply_hex": "02", "state": 2},
                {"event": "GETSTATUS", "time_us": 60, "duration_us": 55, "reply_hex": "000102000500",
                 "state": 5, "poll_ms": 513, "status": 0, "string_index": 0},
                {"event": "stopped", "replies": 2, "frames": 4}]
        summary = summarize(rows)
        self.assertEqual(summary["poll_ms"], {"513": 1})
        self.assertEqual(summary["longest_getstatus"]["duration_us"], 55)
        self.assertFalse(summary["flash_ready"])
        for index, changes in ((0, dict(calibration_only=True)), (2, dict(event="error")),
                               (4, dict(duration_us=56)), (4, dict(reply_hex="0001")),
                               (4, dict(status=1)), (5, dict(replies=3)), (5, dict(frames=2))):
            altered = rows.copy()
            altered[index] = dict(rows[index], **changes)
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                summarize(altered)
        with self.assertRaises(ValueError):
            summarize(rows[:-1])

    def test_verified_port_calibration_preserves_first_state(self):
        data = HEADER + setup(5, 1) + packet(b"\x02", completed=True)
        events = list(replies(BytesIO(data), 3, 9, verified_update=True))
        self.assertEqual([r["event"] for r in events], ["calibrated", "GETSTATE"])
        self.assertEqual(events[-1]["state"], 2)
        with self.assertRaises(ValueError):
            list(replies(BytesIO(data[:-1] + b"\xff"), 3, 9, verified_update=True))

    def test_official_status_observations(self):
        root = Path(__file__).resolve().parents[1]
        fixture = json.loads((root / "tests/fixtures/stock-status-1.2.1.json").read_bytes())
        self.assertEqual(fixture["getstate"], [2])
        self.assertEqual(fixture["leading_busy_idle_pairs"], 3023)
        self.assertEqual(fixture["getstatus_count"], 6047)
        self.assertEqual(fixture["status_codes"], {"0": 6047})
        self.assertEqual(fixture["longest_getstatus"]["ordinal"], 1)
        self.assertEqual(fixture["longest_getstatus"]["poll_ms"], 0)
        self.assertEqual(fixture["last_getstatus"]["state"], 7)
        self.assertEqual(fixture["last_getstatus"]["poll_ms"], 1)
        source = root / "out/status-ad3c5f55205b/events.jsonl"
        if source.exists():
            self.assertEqual(report(source), fixture)
            rows = [json.loads(line) for line in source.read_bytes().splitlines()]
            first, second = [r for r in rows if r["event"] == "GETSTATUS"][:2]
            for key in ("reply_hex", "state"):
                first[key], second[key] = second[key], first[key]
            altered = summarize(rows)
            self.assertEqual(altered["states"], fixture["states"])
            self.assertEqual(altered["leading_busy_idle_pairs"], 0)

    def test_display_results_without_private_inputs(self):
        from tools import bank_display_trial as trial
        results = json.loads((trial.ROOT / "tests/fixtures/display-trials.json").read_bytes())
        for build, (digest, sessions) in trial.SESSIONS.items():
            result = results[build.version]
            self.assertEqual(result["sha256"], digest)
            for key, session, trace, mode in sessions:
                observation = result[key]
                self.assertEqual(observation["trace_sha256"], trace)
                self.assertEqual(observation["separately_observed_usb_mode"], mode)
                self.assertEqual(observation["last_reply"], "000100000700")
                self.assertEqual(observation["replies"], 382 if key == "diagnostic" else 6048)
            self.assertFalse(result["flash_ready"])
            if build.path.exists():
                self.assertEqual(result, trial.inspect(build))

    def test_fail_closed(self):
        for trace in (CALIBRATE[:-1], setup(5, 1) + packet(b"\x02", completed=True),
                      CALIBRATE + setup(5, 1), CALIBRATE + setup(5, 1) * 2,
                      CALIBRATE + setup(5, 1) + packet(b"\x02", completed=True, token=1),
                      CALIBRATE + setup(5, 1) + packet(b"\x02", completed=True, status=1),
                      CALIBRATE + packet(bytes(8), device=2)):
            with self.subTest(length=len(trace)), self.assertRaises(ValueError):
                self.decode(trace)
        with self.assertRaises(ValueError):
            list(replies(BytesIO(HEADER[:16] + bytes(4) + HEADER[20:] + CALIBRATE), 3, 9))

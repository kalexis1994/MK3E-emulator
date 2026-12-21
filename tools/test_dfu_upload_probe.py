"""Simulated driver and USBPcap controls. No live device."""
import ctypes as c
import json
from pathlib import Path
from io import BytesIO
import unittest
from unittest.mock import Mock

from .dfu_upload_probe import first_block
from .keylab_status import replies
from .test_keylab_status import HEADER, packet, setup


class UploadTests(unittest.TestCase):
    def query(self, responses):
        self.sent = []
        api = Mock()

        def respond(handle, recipient, kind, request, a, b, length, data, received, timeout):
            self.assertEqual((recipient, kind, a, b, timeout), (1, 1, 0, 0, 1000))
            self.sent.append((request, length))
            value = responses.pop(0)
            if isinstance(value, int):
                return value
            self.assertLessEqual(len(value), length)
            c.memmove(data, value, len(value))
            c.cast(received, c.POINTER(c.c_uint32))[0] = len(value)
            return 0

        api.TUSBAUDIO_ClassVendorRequestIn.side_effect = respond
        return first_block(api, 1)

    def setUp(self):
        self.idle = [bytes.fromhex(v) for v in ("02", "000000000200", "02")]

    def test_only_one_upload_even_with_full_block(self):
        for amount, outcome in [(0, "empty"), (4, "short"), (64, "full_block")]:
            result, payload = self.query(self.idle + [bytes(range(amount)), bytes([9 if amount == 64 else 2])])
            self.assertEqual(payload, bytes(range(amount)))
            self.assertEqual(result["result"], outcome)
            self.assertEqual(self.sent, [(5, 1), (3, 6), (5, 1), (2, 64), (5, 1)])

    def test_never_retry_driver_error(self):
        result, payload = self.query(self.idle + [0x1234])
        self.assertEqual(result["driver_status"], "0x00001234")
        self.assertEqual(payload, b"")
        self.assertEqual(self.sent[-1], (2, 64))

    def test_avoid_non_idle_devices(self):
        for state in range(11):
            if state == 2:
                continue
            for prefix in ([], self.idle[:2]):
                result, _ = self.query(prefix + [bytes([state])])
                self.assertEqual(result["result"], "not_idle")
                self.assertNotIn((2, 64), self.sent)

    def test_nonzero_status_timeout_or_string_stops_before_upload(self):
        for response in ("010000000200", "000100000200", "000000000201"):
            result, _ = self.query(self.idle[:1] + [bytes.fromhex(response)])
            self.assertEqual(result["result"], "not_idle")
            self.assertEqual(self.sent, [(5, 1), (3, 6)])

    def test_state_failure_after_upload_keeps_the_first_response(self):
        result, payload = self.query(self.idle + [b"sample", 0x1234])
        self.assertIn("state_error", result)
        self.assertEqual(payload, b"sample")
        self.assertEqual(self.sent.count((2, 64)), 1)

    def test_upload_not_accepted_without_prior_calibration(self):
        frames = HEADER + setup(2, 64) + packet(bytes(4), completed=True)
        with self.assertRaises(ValueError):
            list(replies(BytesIO(frames), 3, 9, verified_update=True, upload_probe=True))

    def test_captured_upload_failed_on_the_bus_and_the_device_reported_an_error(self):
        folder = Path(__file__).resolve().parents[1] / "tests/fixtures"
        capture = json.loads((folder / "dfu-upload-probe.json").read_bytes())
        api, events = capture["api"], capture["events"]
        self.assertEqual([row["event"] for row in events], [
            "starting", "listening", "calibrated", "GETSTATE", "GETSTATUS", "GETSTATE",
            "DFU_UPLOAD", "GETSTATE", "GETSTATE", "GETSTATUS", "stopped"])
        self.assertEqual([row["reply_hex"] for row in events[3:6]],
                         ["02", "000000000200", "02"])
        for check, wire in zip(api["checks"], events[3:6], strict=True):
            self.assertLessEqual(check.items(), wire.items())
        upload = events[6]
        self.assertEqual((api["block"], api["requested"]), (upload["block"], upload["requested"]))
        self.assertEqual((upload["block"], upload["requested"]), (0, 64))
        self.assertEqual((upload["returned"], api["reported_bytes"]), (0, 0))
        self.assertEqual(upload["usb_status"], "0xc0000004")
        self.assertEqual(api["driver_status"], "0xef000004")
        self.assertTrue(api["profile_stable"])
        self.assertEqual([row["reply_hex"] for row in events[7:10]],
                         ["0a", "0a", "0f0000000a00"])
        self.assertEqual(events[-1], {"event": "stopped", "frames": 14, "replies": 7})
        self.assertFalse(capture["dump_obtained"])
        self.assertIsNone(capture["read_protection"])

    def test_transport_evidence_excludes_file_content(self):
        for size, status in [(0, 0), (4, 0), (64, 0), (0, 0xc0000004)]:
            frames = (HEADER + setup(5, 1) + packet(bytes([2]), completed=True)
                      + setup(2, 64) + packet(bytes([31])*size, completed=True, status=status))
            events = list(replies(BytesIO(frames), 3, 9, verified_update=True, upload_probe=True))
            self.assertEqual(events[-1], dict(event="DFU_UPLOAD", block=0, requested=64, returned=size,
                                              usb_status=f"0x{status:08x}", time_us=400, duration_us=400))
            self.assertEqual(len(list(replies(BytesIO(frames), 3, 9, verified_update=True))), 2)

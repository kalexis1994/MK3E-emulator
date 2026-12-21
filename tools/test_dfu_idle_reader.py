"""Check the fixed reads, idle guard and driver cleanup without a USB device."""
import ctypes as c
import json
from io import BytesIO
import unittest
from unittest.mock import Mock

from tools import dfu_idle_reader as reader, driver_readback as driver, dfu_idle_evidence, keylab_status
from tools.test_keylab_status import HEADER, packet, setup

CONFIG = bytes(json.loads((reader.usb.ROOT / "tests/fixtures/physical-update-usb.json").read_bytes())["configuration"])


class ReadTests(unittest.TestCase):
    def setUp(self):
        self.sent = []
        self.responses = ["02", "000000000200", "02"]

        def reply(handle, recipient, kind, request, index, value, length, buf, received, timeout):
            self.assertEqual((recipient, kind, index, value, timeout), (1, 1, 0, 0, 1000))
            self.sent.append((request, length))
            payload = bytes.fromhex(self.responses.pop(0))
            c.memmove(buf, payload, len(payload))
            c.cast(received, driver.OUTPUT)[0] = len(payload)
            return 0

        def configure(handle, buf, capacity, size):
            c.memmove(buf, CONFIG, len(CONFIG))
            c.cast(size, driver.OUTPUT)[0] = len(CONFIG)
            return 0

        def mode(handle, output):
            c.cast(output, driver.OUTPUT)[0] = 1
            return 0

        self.api = Mock()
        self.api.TUSBAUDIO_EnumerateDevices.return_value = 0
        self.api.TUSBAUDIO_GetDeviceCount.return_value = 1
        self.api.TUSBAUDIO_OpenDeviceByIndex.return_value = 0
        self.api.TUSBAUDIO_GetDeviceUsbMode.side_effect = mode
        self.api.TUSBAUDIO_GetUsbConfigDescriptor.side_effect = configure
        self.api.TUSBAUDIO_ClassVendorRequestIn.side_effect = reply
        self.api.TUSBAUDIO_CloseDevice.return_value = 0

    def test_default_only_requests_state(self):
        rows = reader.query_device(self.api, CONFIG, False)
        self.assertEqual(self.sent, [(5, 1)])
        self.assertEqual(rows[0]["state"], 2)
        self.api.TUSBAUDIO_CloseDevice.assert_called_once()

    def test_idle_sandwich(self):
        rows = reader.query_device(self.api, CONFIG, True)
        self.assertEqual(self.sent, [(5, 1), (3, 6), (5, 1)])
        self.assertEqual([r["state"] for r in rows], [2, 2, 2])

    def test_other_states_stop_immediately(self):
        for state in range(11):
            if state != 2:
                self.responses = [f"{state:02x}"]
                self.assertEqual(len(reader.query_device(self.api, CONFIG, True)), 1)

    def test_no_retry_on_status_change(self):
        for payload in ("000100000700", "000100000200", "010000000a00", "000000000201", "010000000200"):
            self.responses = ["02", payload]
            self.assertEqual(len(reader.query_device(self.api, CONFIG, True)), 2)

    def test_no_request_on_wrong_profile(self):
        with self.assertRaises(ValueError):
            reader.query_device(self.api, bytes(27), True)
        self.assertFalse(self.sent)
        self.api.TUSBAUDIO_CloseDevice.assert_called_once()

    def test_malformed_reply_closes_device(self):
        for payload in ("", "ff"):
            self.responses = [payload]
            with self.assertRaises(ValueError):
                reader.query_device(self.api, CONFIG, True)
        self.assertEqual(self.sent, [(5, 1), (5, 1)])
        self.assertEqual(self.api.TUSBAUDIO_CloseDevice.call_count, 2)

    def test_unknown_request_rejected(self):
        with self.assertRaises(ValueError):
            reader.read_reply(self.api, 0, (5, 1))
        self.assertFalse(self.sent)


class EvidenceTests(unittest.TestCase):
    def test_physical_idle_session(self):
        record = json.loads((reader.usb.ROOT / "tests/fixtures/dfu-idle-reads.json").read_bytes())
        report = dfu_idle_evidence.verify(record["first"], record["second"], record["events"])
        self.assertEqual(report["second"]["replies"][1]["reply_hex"], "000000000200")
        self.assertIsNone(report["application_entered"])

    def test_independent_capture_checks_order_direction_and_count(self):
        payload = bytearray(HEADER)
        for ordinal, (code, response) in enumerate([(5, "02"), (5, "02"), (3, "000000000200"), (5, "02")]):
            data = bytes.fromhex(response)
            for frame in (setup(code, len(data)), packet(data, completed=True)):
                payload.extend((ordinal + 1).to_bytes(4, "little") + frame[4:])
        transactions = list(keylab_status.replies(BytesIO(payload), 3, 9, verified_update=True))
        events = [dict(event="starting", calibration_only=False), dict(event="listening"),
                  *transactions, dict(event="stopped", replies=4, frames=8)]
        api = [{k: v for k, v in row.items() if k not in ("duration_us", "time_us")}
               for row in transactions[1:]]
        first = dict(stage="update", profile_stable=True, replies=api[:1])
        second = dict(stage="update", profile_stable=True, replies=api[1:])
        dfu_idle_evidence.verify(first, second, events)
        with self.assertRaises(ValueError):
            dfu_idle_evidence.verify(first, second, events[:-1])
        events[-1]["frames"] += 2
        with self.assertRaises(ValueError):
            dfu_idle_evidence.verify(first, second, events)
        events[-1]["frames"] -= 2
        first["replies"][0]["reply_hex"] = "0a"
        with self.assertRaises(ValueError):
            dfu_idle_evidence.verify(first, second, events)

"""Bounded Update label reads and synthetic capture checks."""
import json
import struct
import unittest
from io import BytesIO
from unittest.mock import Mock, patch

from tools import dfu_string_labels as labels, dfu_timing, keylab_status, usb_label_evidence
from tools.test_dfu_reads import label
from tools.test_keylab_status import HEADER, packet


class LabelTests(unittest.TestCase):
    def setUp(self):
        self.profile = dfu_timing.fixture("physical-update-usb")
        self.indices = []
        self.api = Mock()

        def respond(handle, index, language, text, capacity):
            self.indices.append(index)
            self.assertEqual(language, 0x409)
            if index == 4:
                return 1
            text.value = labels.ADVERTISED.get(index, "USB Interface")
            return 0

        self.api.TUSBAUDIO_GetUsbStringDescriptorString.side_effect = respond

    def test_no_serial_or_arbitrary_string(self):
        for index in (0, 3, 7, 255):
            with self.assertRaises(ValueError):
                labels.read_label(self.api, 0, index)
        self.assertFalse(self.indices)

    def test_stop_on_serial_layout_change(self):
        self.profile["device"][16] = 4
        with self.assertRaises(ValueError):
            labels.read_labels(self.api, 0, self.profile)
        self.assertFalse(self.indices)

    def test_optional_failure_is_reported_without_retry(self):
        with patch.object(labels.idle, "read_reply", return_value=dict(state=2)) as request:
            result = labels.read_labels(self.api, 0, self.profile)
        self.assertEqual(request.call_count, 3)
        self.assertEqual(self.indices, [1, 2, 6, 4, 5])
        self.assertIn("driver_error", result["optional"][0])
        self.assertEqual(result["optional"][1]["text"], "USB Interface")

    def test_stop_on_state_change(self):
        with patch.object(labels.idle, "read_reply", side_effect=[dict(state=2), dict(state=10)]):
            with self.assertRaisesRegex(ValueError, "DFU state"):
                labels.read_labels(self.api, 0, self.profile)
        self.assertEqual(self.indices, [1, 2, 6, 4])

    def test_capture_records_no_serial_or_string_payload(self):
        setup = packet(struct.pack("<BBHHH", 128, 6, 0x304, 0x409, 256))
        error = packet(b"", completed=True, status=0xc0000004)
        known = b"".join(label(i, text) for i, text in labels.ADVERTISED.items())
        payload = known + label(3, "private") + setup + error + label(5, "unknown")
        rows = list(keylab_status.replies(BytesIO(HEADER + payload), 3, 9,
                                          verified_update=True, public_reads=True))
        self.assertEqual([r["value"] for r in rows[:-1]], [769, 770, 774, 772, 773])
        self.assertEqual(rows[-3]["usb_status"], "0xc0000004")
        self.assertNotIn("private", json.dumps(rows))
        self.assertNotIn("unknown", json.dumps(rows))
        self.assertEqual(rows[-1], dict(event="labels_checked", count=3))

    def test_recorded_lengths_and_jack_names(self):
        data = dfu_timing.fixture("usb-string-labels")
        known = data["update"]
        self.assertEqual(known["additional_labels"], [dict(index=4, text="DFU Config"),
                                                       dict(index=5, text="DFU Interface")])
        self.assertEqual([s["text"] for s in data["normal"]["midi_labels"]],
                         dfu_timing.fixture("physical-usb")["ports"])
        reads = [(e["value"] - 768, e["returned"]) for e in data["events"] if e["event"] == "descriptor"]
        self.assertEqual(reads, [(1, 16), (2, 46), (6, 20), (4, 22), (5, 28)] * 2)
        self.assertEqual([e["state"] for e in data["events"] if e["event"] == "GETSTATE"], [2]*6)

    @unittest.skipUnless((labels.idle.usb.OUT / "status-4c6579edbd06/normal-midi.json").exists(),
                         "Private observations required")
    def test_replay(self):
        folder = labels.idle.usb.OUT / "status-4c6579edbd06"
        self.assertEqual(usb_label_evidence.replay(folder), dfu_timing.fixture("usb-string-labels"))

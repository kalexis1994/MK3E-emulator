"""Synthetic Windows hub replies. No hardware access."""
import struct
import unittest
from unittest.mock import Mock, patch

from tools import watch_keylab_boot as boot


def port_response(device, status=1):
    data = bytearray(35)
    struct.pack_into("<I18s", data, 0, 4, device)
    struct.pack_into("<H", data, 25, 42)
    struct.pack_into("<I", data, 31, status)
    return bytes(data)


class KeyLabBootTests(unittest.TestCase):
    def test_exact_device_descriptor_required_before_any_follow_up(self):
        self.assertEqual(set(boot.DEVICES.values()), {"normal", "update", "private-test", "usb-entry-005"})
        for device, stage in boot.DEVICES.items():
            self.assertEqual(boot.connection(port_response(device), 4), (stage, 42))
            other = bytearray(device)
            other[12] ^= 1
            self.assertEqual(boot.connection(port_response(other), 4), ("unrecognized", 42))
            self.assertEqual(boot.connection(port_response(device, 0), 4), ("disconnected", None))

    def test_wrong_port_and_truncated_responses_are_rejected(self):
        valid = port_response(boot.usb.PRIVATE_DEVICE)
        for response in (valid[:-1], b""):
            with self.assertRaises(ValueError):
                boot.connection(response, 4)
        with self.assertRaises(ValueError):
            boot.connection(valid, 5)

    def replay(self, responses, verifications):
        stop = Mock()
        stop.exists.side_effect = [False] * len(responses) + [True]
        events = []
        with patch.object(boot, "verify", side_effect=verifications) as verify, \
                patch.object(boot.time, "sleep"):
            boot.watch({"port": 4}, Mock(side_effect=responses),
                       lambda event, **fields: events.append(dict(event=event, **fields)),
                       30, stop)
        self.assertEqual(verify.call_count, len(verifications))
        return events

    def test_mode_changes_require_verified_descriptors(self):
        stock = port_response(boot.reference("physical-usb.json"))
        update = port_response(boot.reference("physical-update-usb.json"))
        events = self.replay([stock, stock, b"", update, update, stock],
                             [(42, 215), (42, 27), (42, 215)])
        self.assertEqual([e["stage"] for e in events if e["event"] == "verified"],
                         ["normal", "update", "normal"])
        self.assertEqual(events[-1]["unavailable_samples"], 1)
        self.assertEqual(events[-1]["verification_errors"], 0)

    def test_shared_id_and_address_race_never_count_as_a_boot(self):
        events = self.replay([port_response(boot.usb.PRIVATE_DEVICE), port_response(bytes(18)),
                              port_response(boot.usb.PRIVATE_DEVICE)],
                             [ValueError("Unexpected label"), (43, 124)])
        self.assertFalse(any(e["event"] == "verified" for e in events))
        self.assertEqual(events[-1]["verification_errors"], 2)

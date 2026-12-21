"""Offline checks of RF 05 recognition and transition handling."""
import json
import unittest
from unittest.mock import Mock, patch

from tools import usb_entry_marker as marker, watch_keylab_boot as boot
from tools.test_watch_keylab_boot import port_response


def example():
    return dict(device=list(marker.DEVICE), configuration=list(marker.CONFIGURATION),
                manufacturer="RackForge", product="RackForge Entry 0.0.5",
                configuration_name="RF05-01-02-00-FFFF",
                next_configuration_name="RF05-01-02-00-0000", address=42)


class EntryTests(unittest.TestCase):
    def test_cross_check_arm_output(self):
        path = boot.usb.OUT / "usb-entry.json"
        if not path.is_file():
            self.skipTest("Run the offline usb-entry command first")
        report = json.loads(path.read_bytes())
        self.assertEqual(report["device"], list(marker.DEVICE))
        self.assertEqual(report["configuration"], list(marker.CONFIGURATION))

    def test_wrap_is_consecutive(self):
        self.assertEqual(marker.witness(example()), dict(primask=1, control=2, ipsr=0,
                                                      first_read=65535, second_read=0))

    def test_reject_frozen_skipped_and_inconsistent_markers(self):
        for label in ["RF05-01-02-00-FFFF", "RF05-01-02-00-0001", "RF05-01-00-00-0000",
                      "RF05-00-02-00-0000", "RF05-01-02-01-0000", "RF05", ""]:
            with self.subTest(label=label), self.assertRaises(ValueError):
                marker.witness(dict(example(), next_configuration_name=label))

    def test_shared_id_does_not_prove_entry(self):
        for change in (dict(device=list(boot.usb.PRIVATE_DEVICE)), dict(product="Unknown"),
                       dict(configuration=list(boot.usb.PRIVATE_CONFIG)), dict(manufacturer="")):
            with self.subTest(change=change), self.assertRaises(ValueError):
                marker.witness(dict(example(), **change))

    def test_hub_requires_consecutive_reads_on_same_address(self):
        for address in [42, 43]:
            events = []
            stop = Mock()
            stop.exists.side_effect = [False, True]
            with patch.object(boot.usb, "capture", return_value=dict(example(), address=address)), \
                    patch.object(boot.time, "sleep"):
                boot.watch({"port": 4}, Mock(return_value=port_response(marker.DEVICE)),
                           lambda event, **fields: events.append(dict(event=event, **fields)), 30, stop)
            verified = [e for e in events if e["event"] == "verified"]
            self.assertEqual(len(verified), int(address == 42))
            if verified:
                self.assertEqual(verified[0]["entry"], marker.witness(example()))

class PhysicalEntryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        path = boot.usb.ROOT / "tests/fixtures/usb-entry-trial.json"
        cls.record = json.loads(path.read_bytes())

    def test_cold_start_still_returns_to_update(self):
        data = self.record
        self.assertEqual(data["diagnostic_mode_after_transfer"], "update")
        self.assertEqual(data["mode_after_button_free_restart"], "update")
        self.assertEqual(data["mode_after_recovery"], "normal")
        self.assertFalse(data["live_marker_observed"])
        self.assertIsNone(data["application_entered"])
        self.assertFalse(data["flash_contents_verified"])
        self.assertTrue(data["same_terminal_reply"])
        self.assertTrue(data["recovery_vs_stock"]["matching_stock_status_sequence"])
        self.assertEqual(data["diagnostic"]["total_replies"], 180)
        self.assertEqual(data["diagnostic"]["leading_busy_idle_pairs"], 89)
        self.assertEqual(data["diagnostic"]["status_codes"], {"0": 179})
        self.assertEqual(data["recovery"]["total_replies"], 6048)

    def test_replay_private_session_when_present(self):
        from tools import usb_entry_evidence as evidence
        files = [evidence.HUB, evidence.DIAGNOSTIC, evidence.RECOVERY, evidence.trial.USB_ENTRY.path]
        if not all(path.exists() for path in files):
            self.skipTest("Local USB entry trial inputs required")
        self.assertEqual(evidence.inspect(), self.record)

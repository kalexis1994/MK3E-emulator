"""Correlate the 0.0.9 USB transfer, enumeration and display trial offline."""
from hashlib import sha256
import json
import os
from pathlib import Path
import unittest

from tools import official_update_timeline as host, paired_usb_report as paired, usb_descriptors as usb
from tools.dfu_timing import fixture
from tools.stock_history import OUT


class SmallMidiTests(unittest.TestCase):
    def test_display_on_dedicated_profile(self):
        record = fixture("small-midi")
        usb.validate("small-midi", record["usb"])
        monitors = record["monitors"]
        self.assertEqual(monitors["timing"]["stage"], "small_lab_candidate")
        self.assertIsNone(monitors["timing"]["application_entered"])
        self.assertTrue(monitors["download"]["bytes_match"])
        self.assertEqual(monitors["download"]["compared_bytes"], 17888)
        self.assertEqual(monitors["dfu_pairs"], 280)
        self.assertEqual(record["host"]["acknowledged"], list(range(1, 25)))
        self.assertEqual(record["host"]["last_poll_sequence"], 24)
        self.assertTrue(record["owner_observation"]["link_online_seen"])
        self.assertTrue(record["owner_observation"]["gallery_seen"])
        self.assertTrue(record["owner_observation"]["return_to_waiting"])
        desktop = record["desktop"]
        self.assertEqual(desktop["frames_acknowledged"], 34)
        self.assertEqual(desktop["reconnect_full_frames"], 1)
        self.assertEqual(desktop["resumed_sha256"], desktop["host_frame_sha256"][0])
        self.assertTrue(desktop["simulated_controls"])
        self.assertFalse(desktop["lcd_readback"])

    def test_shared_pid_is_insufficient(self):
        descriptor = fixture("small-midi")["usb"]
        for key, other in (("configuration", list(usb.PRIVATE_CONFIG)), ("product", "RackForge SMALL Lab"),
                           ("device", list(usb.marker.DEVICE)), ("manufacturer", "Other")):
            with self.subTest(key=key), self.assertRaises(ValueError):
                usb.validate("small-midi", {**descriptor, key: other})

    @unittest.skipUnless(os.environ.get("KEYLAB_REPLAY_PRIVATE") == "1", "Local session files required")
    def test_monitor_replay(self):
        record = fixture("small-midi")
        expected = record["monitors"]
        folder, = [p.parent for p in OUT.glob("paired-*/result.json")
                   if json.loads(p.read_bytes()).get("status_sha256") == expected["status_sha256"]]
        root = Path(os.environ["LOCALAPPDATA"], "KeyLab61Lab")
        log, = [p for p in root.glob("mcc-*/startup.log")
                if sha256(p.read_bytes()).hexdigest() == expected["mcc_log_sha256"]]
        archive, = (OUT / "small-midi-009").glob("*.kle3")
        self.assertEqual(paired.download_report(folder, archive)["download_comparison"], expected["download"])
        self.assertEqual(paired.replay(folder, analyze=paired.transfer), expected["timing"])
        observation = host.mcc_observations(log.read_bytes(), expected_bytes=17888)
        self.assertEqual(observation["progress"], expected["mcc_progress"])
        self.assertEqual(sha256((archive.parent / "demo.log").read_bytes()).hexdigest(), record["host"]["log_sha256"])
        gallery = (archive.parent / "desktop-gallery.log").read_bytes()
        self.assertEqual(sha256(gallery).hexdigest(), record["desktop"]["log_sha256"])
        self.assertIn(b"acknowledged 34 gallery updates", gallery)
        self.assertIn(b"1 passed; 0 failed", gallery)

"""Offline controls for the Windows removal comparison. No Windows queries."""
import unittest

from tools import usb_boot_history as history
from tools.dfu_timing import fixture


class RemovalComparisonTests(unittest.TestCase):
    def setUp(self):
        removal = dict(previous="update", returning="normal", offset_us=500_000)
        self.windows = dict(run=dict(removals=[removal], digest="test", duration_us=900_000))
        self.event = dict(family="keylab", offset_us=501_000, device_count=1)

    def test_shared_id_removal_stays_separate(self):
        lab = dict(self.event, family="shared_lab", offset_us=530_000)
        sessions = history.compare(self.windows, {"run": [self.event, lab]})
        self.assertEqual(sessions["run"]["shared_lab_removals"], 1)
        self.assertEqual(sessions["run"]["removals"], [
            dict(previous="update", returning="normal", device_count=1, delta_us=1000)])

    def test_reject_missing_extra_or_unaligned_observations(self):
        for observations in [{}, {"run": []}, {"run": [self.event] * 2},
                             {"run": [dict(self.event, offset_us=680_000)]},
                             {"run": [dict(self.event, family="shared_lab")]}]:
            with self.subTest(observations=observations), self.assertRaises(ValueError):
                history.compare(self.windows, observations)

    def test_revision_keys_follow_little_endian_descriptors(self):
        self.assertEqual(history.revision_keys(), dict(normal="1C75028C1201",
                                                       update="1C75028C0200", rf05="120900010005"))

    def test_portable_summary_and_provenance(self):
        data = fixture("usb-boot-history")
        sessions = data["sessions"]
        sources = history.hub_sources()
        sources.update(official=fixture("official-update-timeline")["usb"]["transfer"]["hashes"][0],
                       logo=fixture("logo-trial")["trial"]["hashes"][0],
                       logo_recovery=fixture("logo-trial")["recovery"]["hashes"][0])
        self.assertEqual({k: v["source_sha256"] for k, v in sessions.items()}, sources)
        summary = history.summarize(sessions)
        self.assertEqual(summary, data["summary"])
        self.assertEqual(summary["aligned_removals"], 21)
        self.assertEqual(summary["shared_lab_removals"], 0)
        self.assertEqual(summary["by_previous_profile"], dict(normal=[11] * 7, update=[1] * 14))
        self.assertEqual([r["returning"] for r in sessions["rf05"]["removals"]],
                         ["update", "update", "update", "normal"])
        for key in ("application_entry", "processor_reset", "bootloader_rejection"):
            self.assertIsNone(data[key])

    def test_replay_guest_marker_pairs_when_available(self):
        import json
        from tools.usb_entry_marker import witness
        path = history.OUT / "boot-evidence/usb-entry.json"
        if not path.is_file():
            self.skipTest("Run usb-entry --output out/boot-evidence first")
        data = json.loads(path.read_bytes())
        self.assertEqual(data["payload_sha256"], fixture("usb-entry-trial")["package"]["payload_sha256"])
        for stage, count in [("before", 1), ("after_usb_reset", 3), ("after_fresh_entry", 1)]:
            first, second = data["reset_comparison"][stage]
            result = witness(dict(device=data["device"], configuration=data["configuration"],
                                  manufacturer="RackForge", product="RackForge Entry 0.0.5",
                                  configuration_name=first, next_configuration_name=second))
            self.assertEqual(result["first_read"], count)

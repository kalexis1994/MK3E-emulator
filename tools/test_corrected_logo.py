"""Verify the observed RF TEST transition without treating a host error as a loader verdict."""
from hashlib import sha256
import json
import os
from pathlib import Path
import unittest

from tools import paired_usb_report as paired, official_update_timeline as host, usb_activity_report as activity
from tools.dfu_timing import fixture
from tools.port_edge_report import require
from tools.stock_history import OUT


def observations(folder, log, reference):
    metadata, edges, rows = paired.replay(folder, analyze=lambda *args: args)
    result = paired.download_report(folder, reference)["download_comparison"]
    status, _ = paired.manifestation(rows)
    observed = activity.transfer_activity(metadata, edges, rows)
    controls = rows[-1]["activity"]["control_metadata"]
    mode = observed["first_control"]
    entry = controls["controls"][0]
    require(not controls["overflow"] and not controls["unmatched"]
            and mode and observed["app_mode_candidates"] == [mode]
            and all(entry[k] == mode[k] for k in ("request", "submitted_us", "completed_us"))
            and entry["requested"] == entry["returned"] == 0, "Incomplete mode request evidence")
    host_data = host.mcc_observations(log.read_bytes(), expected_bytes=result["expected_bytes"])
    clock = json.loads((folder / "clock.json").read_bytes())
    alignment = host.nominal_alignment(host_data, log.stat().st_birthtime_ns // 1000 - clock["origin_unix_us"],
                                       rows[-1]["activity"]["origin_us"])
    require(result["bytes_match"] is True and result["compared_bytes"] == host_data["progress"]["total_bytes"]
            and mode["submitted_us"] < alignment["poll_exit_after_manifest_us"][0]
            and alignment["poll_exit_after_manifest_us"][1] < mode["completed_us"], "Mismatched host session")
    return dict(download=result, dfu_pairs=status["leading_busy_idle_pairs"],
                final_status=status["last_getstatus"]["reply_hex"], timing=observed["timing"],
                mode_request=entry, mode_phase=mode["phase"], mcc_progress=host_data["progress"],
                mcc_alignment=alignment, mcc_log_sha256=host_data["log_sha256"],
                edges_sha256=metadata["edges_sha256"], status_sha256=metadata["status_sha256"],
                max_skew_us=metadata["max_skew_us"], flash_contents_verified=False)


def replay_display_session(expected, directory):
    folder, = [p.parent for p in OUT.glob("paired-*/result.json")
               if json.loads(p.read_bytes()).get("status_sha256") == expected["status_sha256"]]
    root = Path(os.environ["LOCALAPPDATA"], "KeyLab61Lab")
    log, = [p for p in root.glob("mcc-*/startup.log")
            if sha256(p.read_bytes()).hexdigest() == expected["mcc_log_sha256"]]
    reference, = (OUT / directory).glob("*.kle3")
    return observations(folder, log, reference)


class RustDisplayTests(unittest.TestCase):
    def test_physical_display(self):
        record = fixture("rust-splash")
        result = record["monitors"]
        self.assertTrue(result["download"]["coverage_complete"])
        self.assertTrue(result["download"]["bytes_match"])
        self.assertEqual(result["download"]["compared_bytes"], 193952)
        self.assertEqual(result["dfu_pairs"], 3031)
        self.assertEqual(result["mcc_progress"]["total_bytes"], 193952)
        self.assertEqual(result["timing"]["stage"], "normal")
        self.assertIsNone(result["timing"]["application_entered"])
        self.assertEqual(record["owner_observation"]["lcd"], "RF RUST TICK 0010")
        self.assertTrue(record["owner_observation"]["normal_operation_returned"])

    @unittest.skipUnless(os.environ.get("KEYLAB_REPLAY_PRIVATE") == "1", "Local session files required")
    def test_replay_three_monitors(self):
        expected = fixture("rust-splash")["monitors"]
        self.assertEqual(replay_display_session(expected, "rust-splash-61"), expected)


class CorrectedLogoTests(unittest.TestCase):
    def test_physical_trial(self):
        record = fixture("corrected-logo")
        result = record["monitors"]
        self.assertTrue(result["download"]["coverage_complete"])
        self.assertTrue(result["download"]["bytes_match"])
        self.assertEqual(result["download"]["compared_bytes"], 193412)
        self.assertEqual(result["dfu_pairs"], 3023)
        self.assertEqual(result["final_status"], fixture("logo-trial")["trial"]["final_status"])
        self.assertEqual(result["mode_phase"], "failed")
        control = fixture("stock-ucx-1.2.1")["nonzero_usb_completions"][0]
        self.assertEqual(result["mode_request"]["usb_status"].upper(), control["status"].upper())
        self.assertEqual(result["timing"]["stage"], "normal")
        self.assertTrue(record["owner_observation"]["modified_logo_seen"])
        self.assertFalse(result["flash_contents_verified"])
        self.assertIsNone(result["timing"]["application_entered"])

    @unittest.skipUnless(os.environ.get("KEYLAB_REPLAY_PRIVATE") == "1", "Local session files required")
    def test_replay_three_monitors(self):
        expected = fixture("corrected-logo")["monitors"]
        self.assertEqual(replay_display_session(expected, "logo-sum-61"), expected)

"""Portable evidence checks and optional replay on the original MCC installation."""
from importlib.util import find_spec
import unittest

from tools import mcc_update_flow as audit
from tools.dfu_timing import fixture


class MccFlowTests(unittest.TestCase):
    def setUp(self):
        self.record = fixture("mcc-update-flow")

    def test_polling_can_stop_before_worker_returns(self):
        progress = self.record["progress"]
        states = {s["driver"]: s for s in progress["states"]}
        driver = self.record["driver"]
        final = states[driver["worker_zero_return"]]
        error = states[driver["worker_nonzero_return"]]
        transition = states[driver["conditional_app_transition"]]
        self.assertEqual([s["label"] for s in [transition, final, error]],
                         ["Entering App Mode", "Finished", "Failed"])
        self.assertEqual([s["mcc"] for s in [transition, final, error]], progress["loop_exit_codes"])
        self.assertEqual(progress["nominal_poll_ms"], 25)
        self.assertTrue(driver["status_reads_local_fields"])
        self.assertTrue(driver["cleanup_can_retry"])
        self.assertEqual(driver["cleanup_wait_argument_ms"], 200)

    def test_same_numeric_code_has_different_meanings(self):
        transfer = fixture("entry-delay-activity")
        for key in ("diagnostic", "recovery"):
            wire = bytes.fromhex(transfer[key]["transfer"]["terminal_reply"])
            self.assertEqual(wire[4], 7)
            self.assertEqual(wire[0], 0)
        failure, = [s for s in self.record["progress"]["states"] if s["mcc"] == 7]
        self.assertEqual(failure["label"], "Failed")
        for field in ("runtime_path", "post_manifest_request", "application_entered"):
            self.assertIsNone(self.record[field])
        self.assertIsNone(self.record["driver"]["measured_cleanup_duration_us"])

    def test_rediscovery_error_uses_the_full_worker_result(self):
        result = self.record["download_result"]
        error = result["rediscovery_timeout"]
        self.assertEqual(result["worker_error_bits"], 32)
        self.assertEqual(result["progress_byte_bits"], 8)
        self.assertEqual(int(error["worker_error"], 16) & 0xff, error["progress_byte"])
        self.assertEqual(error["progress_byte"], 3)
        self.assertEqual((error["manager_result"], error["manager_label"]), (4, "Timeout"))
        self.assertFalse(error["uses_byte_message"])
        self.assertIsNone(error["observed_in_trial"])
        self.assertIsNone(result["actual_worker_error"])
        self.assertIsNone(result["actual_dialog_source"])

    def test_entry_flag_and_user_visible_outcome_are_distinct(self):
        result = self.record["download_result"]
        states = self.record["progress"]["loop_exit_codes"]
        self.assertEqual([result["zero_manager_result_by_mcc_state"][str(s)] for s in states],
                         [True, True, False])
        self.assertFalse(result["nonzero_manager_result"])
        self.assertFalse(result["stalled_progress_result"])
        self.assertTrue(result["outer_loop_has_separate_continue_flag"])

    def test_unrecognized_input_stops_before_disassembly(self):
        from pathlib import Path
        with self.assertRaisesRegex(ValueError, "Unexpected host binary"):
            audit.HostImage(Path(__file__), audit.MCC_HASH)

    @unittest.skipUnless(audit.MCC.exists() and audit.API.exists() and find_spec("capstone"),
                         "Requires pinned MCC, API DLL and Capstone")
    def test_local_static_analysis(self):
        self.assertEqual(audit.replay(), self.record)

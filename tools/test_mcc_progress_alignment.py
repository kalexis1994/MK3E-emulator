"""Offline counter and USB ordering checks with no hardware access."""
import os
import unittest

from tools import mcc_progress_alignment as alignment
from tools.dfu_timing import fixture


class CounterTests(unittest.TestCase):
    def test_product_and_partial_tail(self):
        init = "| 1 | T1 | usb | info | DFUUpdater Init with PID 652 in mode  DFU."
        samples = ["| 2 | T1 | usb | debug | state: In Progress transferred: 0/193412",
                   "| 3 | T1 | usb | debug | state: In Progress transferred: 193408/193412",
                   "| 4 | T1 | usb | debug | state: Entering App Mode transferred: 193412/193412"]
        self.assertEqual(alignment.read_counter([init] + samples),
                         [(2, 0), (3, 193408), (4, 193412)])
        for headers in ([], [init, init], [init.replace("652", "588")]):
            with self.assertRaisesRegex(ValueError, "initialization"):
                alignment.read_counter(headers + samples)
        with self.assertRaisesRegex(ValueError, "Partial"):
            alignment.read_counter([init, samples[0], samples[1].replace("193408", "193410"), samples[2]])

    def test_disjoint_intervals_can_each_fit_on_their_own(self):
        # The first sample needs an offset <= -501. The second needs >= -480.
        fit = alignment.check_counter_model([(1, 0), (3, 68)], [500, 3519], 0, 1)
        self.assertEqual(fit, dict(individual_misses=0, minimum_extra_us=11))

    def test_completion_at_the_sample_counts_and_a_late_one_does_not(self):
        for completion, misses in ((1999, 0), (2000, 1)):
            fit = alignment.check_counter_model([(1, 64)], [completion], 0, 0)
            self.assertEqual(fit, dict(individual_misses=misses, minimum_extra_us=misses))

    def test_report_matches_three_independent_usb_records(self):
        data = fixture("mcc-progress-alignment")
        official = fixture("official-update-timeline")
        pair = fixture("logo-trial")
        sessions = data["sessions"]
        self.assertEqual(sum(s["samples"] for s in sessions.values()), 3365)
        self.assertEqual(sum(s["models"]["busy"]["individual_misses"] for s in sessions.values()), 475)
        for name, run in sessions.items():
            single = name == "official"
            reference = official["usb"]["transfer"] if single else pair[name]
            progress = official["mcc"]["progress"] if single else pair["mcc"][name]
            request = official["usb"]["first_control"] if single else reference["mode_request"]
            self.assertEqual(run["hashes"], reference["hashes"])
            self.assertEqual(run["profile"], reference["timing"]["stage"])
            self.assertEqual(run["samples"], progress["samples"])
            self.assertEqual(run["total_bytes"], progress["total_bytes"])
            self.assertEqual(run["pid"], 652)
            self.assertEqual(run["models"]["idle"]["individual_misses"], 0)
            self.assertEqual(run["models"]["idle"]["minimum_extra_us"], 11 if name == "recovery" else 0)
            self.assertEqual(run["pending_mode_request_us"], [request["submitted_us"], request["completed_us"]])
            lower, upper = run["entering_app_after_manifest_us"]
            self.assertLess(request["submitted_us"], lower)
            self.assertLess(lower, upper)
            self.assertLess(upper, request["completed_us"])
            if not single:
                self.assertIn(2962 * 64, run["progress_bytes_near_logo"])
        self.assertFalse(data["outbound_contents_verified"])
        for key in ("application_entry", "validation_result", "clock_error_bound_us"):
            self.assertIsNone(data[key])

    @unittest.skipUnless(os.environ.get("KEYLAB_REPLAY_PRIVATE") == "1",
                         "Requires the original MCC logs with creation times and USB traces")
    def test_local_replay(self):
        self.assertEqual(alignment.replay(), fixture("mcc-progress-alignment"))

"""Check the evidence required to associate the first USB operation with the driver prediction."""
import unittest

from tools import official_mode_transition as transition
from tools.dfu_timing import fixture


class ModeRequestTests(unittest.TestCase):
    def setUp(self):
        self.transfer = dict(pairs=3023, terminal_reply="000100000700", max_skew_us=12,
                             timing=dict(stage="normal", manifest_to_disconnect_us=520000, detached_us=125000))
        self.request = dict(request="ARTURIA_APP_MODE_CANDIDATE", family="class", direction="out",
                            submitted_us=20000, completed_us=520110, phase="complete")

    def test_signed_offset_and_historical_limits(self):
        result = transition.compare(self.transfer, self.request, [self.request])
        self.assertEqual(result["request_duration_us"], 500110)
        self.assertEqual(result["completion_minus_disconnect_us"], 110)
        self.assertEqual(result["duration_minus_previous_recovery_us"], -100)
        self.assertFalse(result["previous_request_identified"])
        self.assertIsNone(result["custom_application_entered"])
        self.request["completed_us"] = 519900
        result = transition.compare(self.transfer, self.request, [self.request])
        self.assertEqual(result["completion_minus_disconnect_us"], -100)

    def test_absent_ambiguous_or_late_match(self):
        for candidates in (None, [], [self.request]*2, [dict(self.request, submitted_us=20010)]):
            with self.subTest(candidates=candidates), self.assertRaises(ValueError):
                transition.compare(self.transfer, self.request, candidates)

    def test_failed_or_unrelated_operations(self):
        for change in (dict(phase="failed"), dict(request="other"), dict(direction="in"),
                       dict(submitted_us=519999), dict(completed_us=1), dict(completed_us=645000)):
            request = dict(self.request, **change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                transition.compare(self.transfer, request, [request])

    def test_older_logs_cannot_recover_the_setup(self):
        for run in ("diagnostic", "recovery"):
            data = fixture("entry-delay-activity")[run]
            with self.assertRaises(ValueError):
                transition.compare(data["transfer"], data["first_control"], None)

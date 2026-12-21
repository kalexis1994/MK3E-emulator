"""Independent consistency checks for the recorded MCC, USBPcap and hub summaries."""
import unittest

from tools import official_update_timeline as timeline
from tools.dfu_timing import fixture


class OfficialTimelineTests(unittest.TestCase):
    def setUp(self):
        self.data = fixture("official-update-timeline")

    def test_control_request_and_completion(self):
        usb = self.data["usb"]
        first = usb["first_control"]
        self.assertEqual(usb["candidate_count"], 1)
        self.assertEqual(timeline.transition.compare(usb["transfer"], first, [first]), usb["comparison"])
        self.assertEqual(usb["comparison"]["request_duration_us"], 499885)
        self.assertLess(abs(usb["comparison"]["completion_minus_disconnect_us"]),
                        usb["transfer"]["max_skew_us"])
        self.assertIsNone(usb["comparison"]["custom_application_entered"])

    def test_mcc_timing_keeps_separate_clocks(self):
        host = self.data["mcc"]
        events = host["report"]["markers"]
        self.assertEqual(events[2]["mcc_state"], 5)
        self.assertEqual(events[3]["elapsed_ms"]-events[2]["elapsed_ms"], 1775)
        self.assertEqual(host["progress"]["first_full_ms"] + 25, events[2]["elapsed_ms"])
        self.assertEqual(timeline.nominal_alignment(host, 61568233, 162050985), self.data["nominal_alignment"])
        self.assertIsNone(self.data["nominal_alignment"]["clock_error_bound_us"])
        with self.assertRaises(ValueError):
            timeline.nominal_alignment(host, 165000000, 162050985)

    def test_reject_regressing_or_partial_download(self):
        def sample(t, state, count):
            return f"| {t} | T123 | usb | debug | state: {state} transferred: {count}/193412"

        rows = [sample(1, "In Progress", 0), sample(2, "In Progress", 128),
                sample(4, "Entering App Mode", 193412)]
        self.assertEqual(timeline.progress(rows)["samples"], 3)
        with self.assertRaises(ValueError):
            timeline.progress(rows[:-1])
        with self.assertRaises(ValueError):
            timeline.progress(rows[:2]+[sample(3, "In Progress", 64)]+rows[2:])

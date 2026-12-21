"""Check live startup formatting, synthetic updates and the original MCC file when present."""
from importlib.util import find_spec
import unittest

from tools import mcc_log_landmarks as audit, mcc_log_report as report
from tools.dfu_timing import fixture


class MccLogReportTests(unittest.TestCase):
    @unittest.skipUnless(audit.MCC.exists() and find_spec("capstone"), "Requires pinned MCC and Capstone")
    def test_pinned_logger(self):
        self.assertEqual(audit.replay(), fixture("mcc-log-landmarks"))

    def test_startup_and_exit_with_redacted_messages_and_replaced_thread_ids(self):
        lines = [
            "| 7         | T12345 | init        | notice  | MIDI Control Center started.",
            "| 457       | T12345 | usb         | warning | private message",
            "| 458       | T12345 | usb         | warning | private message",
            "| 53246     | T12345 | exit        | notice  | MIDI Control Center closed.",
        ]
        self.assertEqual(report.summarize(lines), fixture("mcc-log-startup"))
        self.assertEqual(report.summarize(lines[:-1])["markers"], [dict(kind="started", elapsed_ms=7)])

    def test_poll_exit_cannot_establish_success(self):
        result = report.summarize([
            "|        9 | T  123 | init |  notice | MIDI Control Center started.",
            "|      561 | T  456 | usb  |  notice | Firmware Update Progress: 100",
            "|      562 | T  456 | usb  |  notice | Finished: 5",
            "|     1251 | T  899 | midi |   error | Error during burn: private file",
        ])
        self.assertEqual(result["progress_samples"], 1)
        self.assertEqual(result["markers"][1], dict(kind="poll_exit", elapsed_ms=562, mcc_state=5,
                                                    label="Entering App Mode"))
        self.assertEqual(result["markers"][-1]["kind"], "burn_error")
        self.assertNotIn("private", str(result))
        self.assertIsNone(result["application_entered"])
        self.assertIsNone(result["usb_clock_offset_us"])

    def test_different_outcomes_preserve_order(self):
        result = report.summarize([f"| 11 | T20 | usb | notice | Finished: {code}" for code in (6, 7)])
        self.assertEqual([m["label"] for m in result["markers"]], ["Finished", "Failed"])
        self.assertIsNone(result["bootloader_rejected"])

    def test_other_categories_and_unknown_states_are_not_evidence(self):
        for line in ("| 10 | T24 | midi | notice | Finished: 7",
                     "| 10 | T24 | usb | notice | Finished: 11", "Finished: 5"):
            with self.assertRaises(ValueError):
                report.summarize([line])

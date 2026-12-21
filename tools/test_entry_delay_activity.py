"""Check control metadata minimization and repeat RF 08 evidence offline."""
import unittest

from tools import entry_delay_activity as trial
from tools.dfu_timing import fixture
from tools.test_keylab_status import packet
from tools.usb_activity_window import ActivityWindow, SETUP


class FirstControlTests(unittest.TestCase):
    def test_matching_is_local_and_setup_arguments_are_omitted(self):
        window = ActivityWindow("manifest")
        window.observe_status(100, bytes.fromhex("000100000700"))
        request = SETUP.pack(0xC0, 99, 2345, 987, 7)
        window.observe_frame(103, packet(request, token=10)[16:], 3, 9)
        window.observe_frame(107, packet(b"", completed=True, token=11)[16:], 3, 9)
        control = window.result["first_control"]
        self.assertEqual(control, dict(request="other", submitted_us=3, family="vendor", direction="in"))
        window.observe_frame(110, packet(b"private", completed=True, token=10)[16:], 3, 9)
        self.assertEqual(control, dict(request="other", submitted_us=3, family="vendor",
                                       direction="in", completed_us=10, phase="complete"))

    def test_public_state_read(self):
        window = ActivityWindow("idle")
        window.observe_status(0, bytes.fromhex("000000000200"))
        window.observe_frame(10, packet(SETUP.pack(0xA1, 5, 0, 0, 1))[16:], 3, 9)
        self.assertEqual(window.result["first_control"]["request"], "DFU_GETSTATE")


class RecordedActivityTests(unittest.TestCase):
    def test_shared_timing_does_not_identify_the_request(self):
        data = fixture("entry-delay-activity")
        rf, stock = data["diagnostic"], data["recovery"]
        self.assertEqual(trial.compare(rf, stock), data["comparison"])
        self.assertIsNone(rf["first_control"])
        self.assertEqual(stock["first_control"]["request"], "other")
        self.assertEqual([r["submit_to_disconnect_us"] for r in (rf, stock)], [499119, 500038])
        self.assertEqual([r["failed_completions_after_profile_us"] for r in (rf, stock)], [[4451], [4445]])
        for field in ("application_entered", "bootloader_rejected", "same_control_request", "processor_reset"):
            self.assertIsNone(data["comparison"][field])
        with self.assertRaises(ValueError):
            trial.compare(stock, rf)
        rf["submit_us"] += 1
        with self.assertRaisesRegex(ValueError, "Timing mismatch"):
            trial.compare(rf, stock)

    @unittest.skipUnless(all((p / "result.json").exists() for p in (trial.ATTEMPT, trial.RECOVERY)),
                         "Private captures required")
    def test_local_replay(self):
        self.assertEqual(trial.replay(), fixture("entry-delay-activity"))

"""Synthetic RF 08 controls and separate physical replay checks."""
import unittest

from tools import dfu_timing, entry_delay_evidence as evidence, entry_delay_report as delay, port_marker
from tools.test_port_edges import port, session


class EntryDelayTests(unittest.TestCase):
    def setUp(self):
        self.metadata = dict(clock="system-relative-us", max_skew_us=5, errors=[],
                             edges_sha256="synthetic", status_sha256="synthetic")
        self.usb = [dict(event="starting", calibration_only=False), dict(event="listening"),
                    dict(event="language", time_us=5, duration_us=2),
                    dict(event="GETSTATE", state=2, reply_hex="02", time_us=10, duration_us=3)]
        for index, state in enumerate([4, 5]*15 + [7], start=1):
            poll = int(state == 7)
            self.usb.append(dict(event="GETSTATUS", time_us=index*100, duration_us=3,
                                 reply_hex=bytes([0, poll, 0, 0, state, 0]).hex(),
                                 state=state, poll_ms=poll, status=0, string_index=0))
        self.events = [port(False, 520000)]

    def analyze(self, reconnect=None):
        if reconnect:
            self.events.extend([port(True, reconnect), dict(event="enumerating", time=reconnect+100000),
                                dict(event="enumerated", time=reconnect+300000, success=True),
                                dict(event="profile", time=reconnect+320000, stage="update")])
            self.usb.append(dict(event="language", time_us=reconnect+326000, duration_us=3000))
        edges = session(self.events)
        edges[2]["stage"] = "update"
        usb = self.usb + [dict(event="stopped", replies=len(self.usb)-2, frames=120)]
        result = delay.classify(self.metadata, edges, usb)
        for field in ("application_entered", "bootloader_rejected", "reset_detected"):
            self.assertIsNone(result[field])
        return result["observation"]

    def pulse_train(self):
        time = 4000000
        self.events.append(port(True, time))
        for i, gap in enumerate(port_marker.INTERVALS):
            time += gap
            self.events.append(port(bool(i % 2), time))

    def test_short_return(self):
        self.assertEqual(self.analyze(625000), "update_before_countdown_could_finish")

    def test_late_return_is_ambiguous(self):
        self.assertEqual(self.analyze(4000000), "profile_returned_without_marker")

    def test_no_return_is_ambiguous(self):
        self.assertEqual(self.analyze(), "disconnect_only")

    def test_pulse_train_then_update(self):
        self.pulse_train()
        self.assertEqual(self.analyze(6000000), "pulse_candidate_then_update")

    def test_pulse_train_without_return(self):
        self.pulse_train()
        self.assertEqual(self.analyze(), "pulse_candidate_then_detached")

    def test_partial_train(self):
        self.pulse_train()
        self.events.pop()
        self.assertEqual(self.analyze(), "inconclusive")

    def test_reject_wrong_transfer_size(self):
        del self.usb[4:6]
        with self.assertRaisesRegex(ValueError, "size"):
            self.analyze(625000)

class PhysicalTrialTests(unittest.TestCase):
    def test_observed_return_cannot_prove_rejection(self):
        result = dfu_timing.fixture("entry-delay-trial")
        diagnostic = result["diagnostic"]
        self.assertEqual(diagnostic["initial_states"], [2])
        self.assertEqual(result["recovery"]["initial_states"], [2])
        self.assertEqual(diagnostic["timing"]["stage"], "update")
        self.assertEqual(result["recovery"]["timing"]["stage"], "normal")
        self.assertLess(diagnostic["initial_state_request_to_profile_us"], delay.MINIMUM_US)
        self.assertEqual(diagnostic["pulse_candidates_us"], [])
        self.assertEqual(diagnostic["observation"], "update_before_countdown_could_finish")
        for field in ("application_entered", "bootloader_rejected", "reset_detected"):
            self.assertIsNone(diagnostic[field])

    @unittest.skipUnless(evidence.ATTEMPT.exists() and evidence.RECOVERY.exists()
                         and evidence.ENTRY_DELAY.path.exists(), "Private RF 08 records required")
    def test_private_replay_matches_public_evidence(self):
        self.assertEqual(evidence.replay(), dfu_timing.fixture("entry-delay-trial"))

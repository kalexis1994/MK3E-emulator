"""Portable findings and optional read-only comparison of local archives."""
import os
import unittest

from tools import arturia_member_checks as checks
from tools.dfu_timing import fixture
from tools.logo_transfer_comparison import TRIAL_DIGEST


class MemberCheckTests(unittest.TestCase):
    def test_official_members_and_trials(self):
        data = fixture("arturia-member-checks")
        self.assertEqual(set(data["keylab"]), set(checks.RELEASES))
        self.assertEqual(set(data["trials"]), set(checks.TRIALS))
        for version, row in data["keylab"].items():
            self.assertEqual(row["archive_sha256"], checks.RELEASES[version][1])
            self.assertEqual([m["product"] for m in row["members"]], [588, 652, 716])
        official = [m for row in data["keylab"].values() for m in row["members"]]
        self.assertEqual(len(official), 15)
        self.assertEqual(len(data["minilab"]["members"]), 2)
        self.assertTrue(all(m["header_sum_ok"] and m["body_sum_ok"]
                            for m in official + data["minilab"]["members"]))
        for trial in data["trials"].values():
            self.assertTrue(all(m["header_sum_ok"] for m in trial["members"]))
            self.assertEqual([m["product"] for m in trial["members"] if not m["body_sum_ok"]], [652])
        logo = data["trials"]["logo-trial-61"]
        self.assertEqual(logo["archive_sha256"], TRIAL_DIGEST)
        self.assertEqual(logo["members"][::2], data["keylab"]["1.2.1"]["members"][::2])
        self.assertIsNone(data["loader_enforcement"])
        self.assertIsNone(data["physical_execution"])

    @unittest.skipUnless(os.environ.get("KEYLAB_REPLAY_PRIVATE") == "1", "Private archives required")
    def test_reproduce_local_references(self):
        self.assertEqual(checks.replay(), fixture("arturia-member-checks"))

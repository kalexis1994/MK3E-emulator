"""Offline checks for the same-size logo comparison."""
import unittest

from tools import logo_transfer_comparison as study
from tools.dfu_timing import fixture


class LogoTransferComparisonTests(unittest.TestCase):
    def test_portable_comparison_is_bound_to_ten_distinct_sessions(self):
        data = fixture("logo-transfer-comparison")
        layout = data["layout"]
        self.assertEqual(layout["pairs"], 3023)
        changes = [(r["ordinal"], r["changed_bytes"]) for r in layout["changed_blocks"]]
        self.assertEqual(changes, [(2962, 50), (2963, 44), (2964, 5)])
        self.assertEqual(data["following_pairs"], 59)
        self.assertEqual(data["matching_replies_per_transfer"], 6048)
        rows = data["captures"]
        self.assertEqual([(k, v["profile"], v["status_sha256"]) for k, v in rows.items()],
                         list(study.equal_length_sources(3023)))
        self.assertEqual(len({v["status_sha256"] for v in rows.values()}), 10)
        self.assertEqual([k for k, v in rows.items() if v["profile"] == "update"], ["logo-trial"])
        self.assertFalse(data["member_order_observed"])
        self.assertIsNone(data["validation_result"])
        self.assertIsNone(data["application_entry"])

    def test_no_logo_difference_prevents_alignment(self):
        identical = bytes(193412)
        with self.assertRaisesRegex(ValueError, "Unexpected logo difference"):
            study.compare_members(identical, identical)

    @unittest.skipUnless(study.TRIAL.exists() and study.STOCK.exists(), "Private archives required")
    def test_archives_and_recordings_reproduce_the_snapshot(self):
        self.assertEqual(study.replay(), fixture("logo-transfer-comparison"))

"""Offline regression tests for Ghidra, local USB summaries and lab ELF."""
import unittest
from tools import reset_evidence as evidence


class ResetTests(unittest.TestCase):
    def setUp(self):
        self.row = evidence.stock.history(evidence.OUT / "stock-history")["releases"][-1]
        self.catalog = evidence.load(evidence.CATALOG / "1.2.1.json")
        self.path = evidence.CATALOG / "1.2.1-reset.json"
        if not self.path.exists():
            self.skipTest("Run Invoke-Kle3Catalog.ps1 -IncludeResetExtent locally")

    def test_extent_independent_of_total(self):
        result = evidence.extent(self.row, self.catalog, evidence.load(self.path))
        self.assertEqual(result["copied_bytes"], 5736)
        self.assertEqual(result["flash_source"], 0x080354dc)
        self.assertEqual(result["end_exclusive"], 0x08036b44)
        for field in ("vtor", "reset", "ram_end", "flash_source", "prefix_from_reset"):
            altered = evidence.load(self.path)
            altered["entries"][1][field] += 4
            with self.subTest(field=field), self.assertRaises(ValueError):
                evidence.extent(self.row, self.catalog, altered)

    def test_correlate_separate_installs(self):
        if not (evidence.OUT / "status-ad3c5f55205b/events.jsonl").exists():
            self.skipTest("Local status log required")
        report = evidence.inspect()
        self.assertEqual(len(report["stock"]), 5)
        host = report["mcc_static_manifest"]
        self.assertTrue(host["manifest_reference_on_all_decoded_init_paths"])
        self.assertTrue(host["key_references_on_all_decoded_unknown_product_paths"]["productid"])
        paths = host["file_diagnostic_paths"]
        self.assertTrue(paths["unknown_product_to_invalid_file"])
        self.assertFalse(paths["unknown_product_referenced_on_all_decoded_invalid_file_paths"])
        self.assertEqual(host["host_file_messages"]["Invalid Firmware File"]["owners"], ["manifest"])
        self.assertTrue(host["direct_calls_to_manifest_message_routine"]["dfu_dispatch"])
        self.assertTrue(host["manifest_message_reachable_in_routine"])
        self.assertTrue(host["manifest_call_can_precede_dfu_init"])
        self.assertFalse(host["dfu_init_can_precede_manifest_call"])
        for field in ("info.json", "method", "images", "image_num", "file_name", "productid"):
            self.assertGreater(host["manifest_message_routine_key_references"][field], 0)
        usb = report["separate_official_installs"]
        self.assertEqual(usb["in_count"], 6048)
        self.assertEqual(usb["ucx_out_bytes_minus_reset_extent"], 64)
        self.assertTrue(usb["ordered_in_types_and_lengths_match"])
        self.assertEqual(usb["first_getstatus_us"], [2115023, 2113993])
        self.assertEqual(usb["max_later_getstatus_us"], [4127, 3830])
        self.assertFalse(usb["outbound_content_verified"])
        lab = report["small_private"]
        self.assertEqual(lab["flash_source"] + lab["copied_bytes"], lab["end_exclusive"])
        self.assertEqual(lab["ram_start"], 0x20000004)
        self.assertFalse(report["flash_ready"])

    def test_header_and_version_metadata_are_distinct(self):
        rows = evidence.stock.history(evidence.OUT / "stock-history")["releases"]
        samples = [evidence.header_observation(r, evidence.load(evidence.CATALOG / (r["version"] + ".json")))
                   for r in rows]
        self.assertEqual([r["byte_0a"] for r in samples], [20, 40, 144, 200, 217])
        self.assertEqual({r["byte_0b"] for r in samples}, {1})
        self.assertEqual([r["build"] for r in samples], [722, 552, 637, 695, 746])
        self.assertFalse(any(r["equals_build_in_either_order"] or
                             r["equals_bcdDevice_in_either_order"] for r in samples))
        self.assertEqual(samples[-1]["halfword_aligned_matches"], 0)
        self.catalog["entries"][1]["header_0a_0b"]["bytes_hex"] = "01d9"
        with self.assertRaisesRegex(ValueError, "Model observations disagree"):
            evidence.header_observation(self.row, self.catalog)

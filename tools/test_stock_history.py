"""Only reads the pinned references cached by stock_history.py."""
import unittest
from tools import stock_history as audit


class HistoryTests(unittest.TestCase):
    def test_cached_catalog(self):
        report = audit.history(audit.OUT / "stock-history")
        rows = report["releases"]
        self.assertEqual(report["members_checked"], 15)
        self.assertEqual(report["prefix_before_application_bytes"], 30720)
        self.assertFalse(report["flash_ready"])
        self.assertEqual([r["application_bytes"] for r in rows],
                         [189424, 191708, 192808, 193240, 193348])
        self.assertEqual([r["last_page_if_2k"] for r in rows], [107, 108, 109, 109, 109])
        self.assertFalse(any(r["standard_dfu_suffix_marker"] for r in rows))

    def test_wrong_reference_cannot_enter_history(self):
        with self.assertRaisesRegex(ValueError, "Reference mismatch"):
            audit.inspect_release("1.2.1", b"")

    def test_reject_altered_model_base_or_vectors(self):
        filename, _ = audit.RELEASES["1.2.1"]
        with audit.ZipFile(audit.OUT / "stock-history" / filename) as archive:
            manifest = audit.json.loads(archive.read("info.json"))
            member = archive.read(next(i["file_name"] for i in manifest["images"]
                                       if i["productid"] == "652"))
        for offset in [2, 4, 6, 12, 16, 64, 68]:
            with self.subTest(offset=offset), self.assertRaises(ValueError):
                damaged = bytearray(member)
                damaged[offset] ^= 1
                audit.inspect_member(damaged, 652)
        with self.assertRaises(ValueError):
            audit.inspect_member(member[:64], 652)

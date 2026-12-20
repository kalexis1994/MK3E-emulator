"""Cross-check the Ghidra reports against Python ZIP decoding and physical fixtures."""
import json
import unittest
from pathlib import Path
from zipfile import ZipFile

from tools import stock_history as stock

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"
REPORTS = stock.OUT / "ghidra" / "catalog"


class CatalogTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows = stock.history(stock.OUT / "stock-history")["releases"]
        cls.normal = json.loads((FIXTURES / "physical-usb.json").read_text())
        cls.update = json.loads((FIXTURES / "physical-update-usb.json").read_text())

    def test_file_offsets(self):
        for row in self.rows:
            version = row["version"]
            path = stock.OUT / "stock-history" / stock.RELEASES[version][0]
            with self.subTest(version=version), ZipFile(path) as archive:
                raw = path.read_bytes()
                report = json.loads((REPORTS / f"{version}.json").read_text())
                self.assertEqual(report["zip_sha256"], row["zip_sha256"])
                self.assertEqual(report["archive_bytes"], len(raw))
                self.assertEqual(report["unassigned_container_bytes"], 0)
                self.assertEqual(report["zip_end_record"] + 22, len(raw))
                self.assertEqual(report["directory"], archive.start_dir)
                local, central = 0, archive.start_dir
                for entry, info in zip(report["entries"], archive.infolist(), strict=True):
                    self.assertEqual(entry["file"], info.filename)
                    self.assertEqual(entry["local"], info.header_offset)
                    self.assertEqual(entry["local"], local)
                    self.assertEqual(entry["central"], central)
                    self.assertEqual(raw[entry["data"]:entry["end_exclusive"]], archive.read(info))
                    local = entry["end_exclusive"]
                    central += 46 + len(info.filename.encode("ascii"))
                self.assertEqual(local, archive.start_dir)
                self.assertEqual(central, report["zip_end_record"])

    def test_usb_identity_and_selection(self):
        for row in self.rows:
            version = row["version"]
            path = stock.OUT / "stock-history" / stock.RELEASES[version][0]
            with self.subTest(version=version), ZipFile(path) as archive:
                report = json.loads((REPORTS / f"{version}.json").read_text())
                images = report["entries"][1:]
                self.assertEqual(sorted(i["product"] for i in images), [588, 652, 716])
                selected, = [i for i in images if i["product"] == 652]
                self.assertEqual(selected["file"], row["member_61"])
                device = bytes(self.normal["device"])
                cfg = bytes(self.normal["configuration"])
                for item in images:
                    member = archive.read(item["file"])
                    self.assertEqual(int.from_bytes(member[2:4], "little"), item["product"])
                    app = member[64:]
                    pair = member[10:12]
                    # Read actual member bytes independently of Ghidra's file mapping.
                    self.assertEqual(item["header_0a_0b"], {
                        "bytes_hex": pair.hex(),
                        "as_u16_le": int.from_bytes(pair, "little"),
                        "application_matches": app.count(pair),
                        "halfword_aligned_matches": sum(app[i:i+2] == pair for i in range(0, len(app), 2)),
                    })
                    self.assertEqual(item["application"], item["data"] + 64)
                    self.assertEqual(item["stack_candidates"], member.count(bytes.fromhex("00400220")))
                    self.assertEqual(item["vector_table_candidates"], 1)
                    self.assertEqual(item["prefix_bytes_from_vectors"], 64)
                    self.assertTrue(item["length_matches_vector_extent"])
                    reset = int.from_bytes(app[4:8], "little") & ~1
                    self.assertEqual(item["reset_file_offset"], item["application"] + reset - stock.START)
                    self.assertLess(item["reset_file_offset"], item["end_exclusive"])
                    self.assertEqual(app.count(cfg), 1)
                    self.assertEqual(app.count(device[:12]), 1)
                    offset = app.index(device[:12])
                    self.assertEqual(app.index(cfg) + selected["application"], selected["normal_configuration"])
                    self.assertEqual(offset + selected["application"], selected["device"])
                    revision = int.from_bytes(app[offset + 12:offset + 14], "little")
                    self.assertEqual(f"0x{revision:04X}", selected["bcdDevice"])
                    self.assertEqual(app.count(device), selected["normal_device_exact"])
                    self.assertEqual(app.count(device), int(version == "1.2.1"))
                    for field in ("device", "configuration"):
                        count = app.count(bytes(self.update[field]))
                        self.assertEqual(count, selected[f"update_{field}_exact"])
                        self.assertEqual(count, 0)

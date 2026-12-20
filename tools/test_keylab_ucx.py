"""Synthetic and offline checks of the USB capture. No live USB."""
import json
from pathlib import Path
import struct
import unittest

from tools.keylab_ucx import Monitor, UPDATE_CONFIG
from tools.ucx_report import compare_catalog, inspect, summarize


class UcxTests(unittest.TestCase):
    def setUp(self):
        self.log = []
        self.trace = Monitor((102, 0, 4, 1, 3, 4), self.log.append)
        self.trace.event(3, 0, struct.pack("<QIIII", 10, 0, 102, 0, 4), 0)
        self.change(5, 10, 12, 4)

    def change(self, event, controller, device, port):
        data = struct.pack("<QQQII6I", controller, 1, device, 0, 3, 1, 3, port, 0, 0, 0)
        self.trace.event(event, 0, data, 1)

    def descriptor(self, controller, device, value=512):
        data = bytearray(176)
        struct.pack_into("<QQ", data, 0, controller, device)
        struct.pack_into("<I", data, 76, 27)
        struct.pack_into("<BBHHH", data, 168, 128, 6, value, 0, 27)
        self.trace.event(24, 1, data, 10)

    def test_isolate_and_reenumerate(self):
        self.change(14, 99, 13, 4)
        self.change(14, 10, 14, 5)
        self.descriptor(99, 13)
        self.descriptor(10, 14)
        self.assertEqual(self.trace.count, 0)
        self.descriptor(10, 12)
        self.assertEqual(self.trace.count, 1)
        self.change(15, 10, 12, 4)
        self.descriptor(10, 12)
        self.assertEqual(self.trace.count, 1)
        self.change(14, 10, 15, 4)
        self.descriptor(10, 15)
        self.assertEqual(self.trace.count, 2)
        self.assertEqual(self.log[-1]["size"], 27)

    def test_no_string_content_or_identifiers(self):
        self.descriptor(10, 12, 0x303)
        self.assertEqual(self.trace.count, 0)
        self.descriptor(10, 12, 0x300)
        self.assertEqual(self.log[-1], dict(event="language_list", time=10, stage="complete",
                                            direction="in", request=6, requested=27, size=27, usb_status=0))

    def test_status_only_after_matching_update_config(self):
        fixture = Path(__file__).resolve().parents[1] / "tests/fixtures/physical-update-usb.json"
        self.assertEqual(UPDATE_CONFIG, bytes(json.loads(fixture.read_bytes())["configuration"]))
        def event(bm, request, value, size, read, device=12):
            buf = bytearray(176)
            struct.pack_into("<QQ", buf, 0, 10, device)
            struct.pack_into("<I", buf, 76, size)
            struct.pack_into("<BBHHH", buf, 168, bm, request, value, 0, size)
            self.trace.event(22, 0, buf, 100, read)
        forbidden = lambda _: self.fail("Unexpected transfer data access")
        event(128, 6, 512, 27, forbidden)
        self.trace.status_mode = True
        event(161, 3, 0, 6, forbidden)
        event(128, 6, 512, 27, lambda _: UPDATE_CONFIG)
        self.assertTrue(self.trace.update)
        event(33, 1, 0, 64, forbidden)
        event(128, 6, 771, 32, forbidden)
        event(161, 3, 0, 6, forbidden, device=17)
        event(161, 2, 0, 64, forbidden)
        event(161, 3, 0, 6, lambda _: bytes(6))
        self.assertEqual(self.log[-1]["dfu_reply"], "000000000000")
        event(161, 5, 0, 1, lambda _: b"")
        self.assertEqual(self.trace.missing, 1)
        self.change(15, 10, 12, 4)
        self.change(14, 10, 22, 4)
        event(161, 3, 0, 6, forbidden, device=22)
        self.assertFalse(self.trace.update)


class ReportTests(unittest.TestCase):
    def setUp(self):
        def config(t, size):
            return dict(event="configuration", stage="complete", time=t, size=size, usb_status=0)

        def pair(t, length, status=0):
            data = dict(event="class", direction="out", request=1, requested=length, size=length)
            return [dict(data, stage="submit", time=t, usb_status=1),
                    dict(data, stage="complete", time=t+1, usb_status=status)]

        self.rows = [dict(event="starting", time_unit="us"), dict(event="attached", time=0),
                     dict(event="detached", time=1), dict(event="attached", time=2), config(3, 27),
                     *pair(4, 64), *pair(6, 4), *pair(8, 0, 0xc0000011),
                     dict(event="detached", time=10), dict(event="attached", time=11),
                     config(12, 215), dict(event="stopped", code=0, events_lost=0,
                                           realtime_buffers_lost=0, errors=[], short=0)]

    def test_counts_only_successful_completions(self):
        result = summarize(self.rows)
        self.assertEqual(result["out_runs"], [{"bytes": 64, "count": 1}, {"bytes": 4, "count": 1}])
        self.assertEqual(result["completion_timing"]["first_to_second_out_us"], 2)
        self.assertIsNone(result["completion_timing"]["later_median_us"])
        self.assertEqual(result["successful_nonempty_out_bytes"], 68)
        self.assertEqual(result["interface_control_pairs"], 3)
        self.assertEqual(result["last_control_to_normal_configuration_us"], 3)
        self.assertTrue(result["nonzero_usb_completions"][0]["last_control"])

    def test_missing_or_mismatched_events(self):
        for index in (2, 4, 6, -2, -1):
            rows = self.rows.copy()
            rows.pop(index)
            with self.subTest(index=index), self.assertRaises(ValueError):
                summarize(rows)
        self.rows[6]["direction"] = "in"
        with self.assertRaisesRegex(ValueError, "Cannot pair"):
            summarize(self.rows)

    def test_loss_invalidates_capture(self):
        self.rows[-1]["events_lost"] = 1
        with self.assertRaisesRegex(ValueError, "lost events"):
            summarize(self.rows)


class OfficialCaptureTests(unittest.TestCase):
    def test_ghidra_boundary_must_be_independent_and_consistent(self):
        fixture = Path(__file__).resolve().parents[1] / "tests/fixtures/stock-ucx-1.2.1.json"
        report = json.loads(fixture.read_bytes())
        entry = dict(product=652, data=0, application=64, end_exclusive=193412,
                     prefix_bytes_from_vectors=64, vector_table_candidates=1,
                     length_matches_vector_extent=True)
        catalog = dict(zip_sha256=report["reference_zip_sha256"], entries=[entry])
        self.assertEqual(compare_catalog(report, catalog), report["ghidra"])
        with self.assertRaises(ValueError):
            compare_catalog(report, dict(catalog, zip_sha256="different"))
        for change in (dict(vector_table_candidates=2), dict(prefix_bytes_from_vectors=63),
                       dict(application=63), dict(length_matches_vector_extent=False)):
            with self.subTest(change=change), self.assertRaises(ValueError):
                compare_catalog(report, dict(catalog, entries=[dict(entry, **change)]))

    def test_reproduce_sanitized_fixture_when_sources_present(self):
        root = Path(__file__).resolve().parents[1]
        capture = root / "out/ucx-55cb5339e615"
        catalog = root / "out/ghidra/catalog/1.2.1.json"
        if not (capture / "headers.jsonl").exists() or not catalog.exists():
            self.skipTest("Private source trace and Ghidra catalog are required for regeneration")
        report = inspect(capture)
        report["ghidra"] = compare_catalog(report, json.loads(catalog.read_bytes()))
        self.assertEqual(report, json.loads((root / "tests/fixtures/stock-ucx-1.2.1.json").read_bytes()))
        self.assertFalse(report["ghidra"]["content_identity_verified"])
        self.assertEqual(report["completion_timing"]["longest_successful_in"]["prior_nonempty_out"], 1)

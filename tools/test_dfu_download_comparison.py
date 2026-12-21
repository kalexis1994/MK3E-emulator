"""Synthetic, in-memory USBPcap streams only. No device handles or USB writes."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from tools import keylab_status as capture, paired_usb_report as report
from tools import logo_transfer_comparison as archives
from tools.dfu_download_comparison import load_comparison
from tools.paired_usb_monitor import prepare_comparison
from tools.test_port_edges import session

MEMBER = b"unique-private-contents".ljust(64, b"~") + b"tail"


def package(path, products=("588", "652", "716")):
    images = []
    with ZipFile(path, "w") as archive:
        for i, pid in enumerate(products):
            name = f"member{i}.bin"
            archive.writestr(name, MEMBER if pid == "652" else bytes(len(MEMBER)))
            images.append(dict(productid=pid, image_num=0, file_name=name))
        archive.writestr("info.json", json.dumps(dict(images=images, method="dfu", vendorid="0x1C75")))


def download_frames(member):
    """Pairs of USBPcap setup and completion records, with monotonically increasing times."""
    frames = []

    def control(fields, data=b"", reply=b""):
        token = len(frames) + 100
        frames.extend([(token, capture.SETUP.pack(*fields) + data, False, 0), (token, reply, True, 0)])

    def status(state):
        control((161, 3, 0, 0, 6), reply=bytes([0, int(state == 7), 0, 0, state, 0]))

    control((161, 5, 0, 0, 1), reply=b"\x02")
    chunks = [member[i:i+64] for i in range(0, len(member), 64)]
    for index, chunk in enumerate(chunks):
        control((33, 1, index, 0, len(chunk)), data=chunk)
        status(4)
        status(5)
    control((33, 1, len(chunks), 0, 0))
    status(7)
    return frames


def stream(frames, snapshot=100):
    data = BytesIO()
    data.write(capture.GLOBAL.pack(0xa1b2c3d4, 2, 4, 0, 0, snapshot, 249))
    for stamp, (token, payload, done, status) in enumerate(frames, 1):
        packet = capture.CONTROL.pack(28, token, status, 0, int(done), 3, 9, 0, 2, len(payload),
                                      3 if done else 0) + payload
        data.write(capture.PACKET.pack(1, stamp, min(len(packet), snapshot), len(packet)))
        data.write(packet[:snapshot])
    data.seek(0)
    return data


def decode(reference, frames):
    comparison = prepare_comparison(reference, "update", "manifest")
    events = list(capture.replies(stream(frames), 3, 9, verified_update=True, comparison=comparison))
    return [dict(event="starting", calibration_only=False), dict(event="listening"), *events,
            dict(event="stopped", frames=len(frames), replies=len(events)-1,
                 download_comparison=comparison.result())]


def paired_folder(root, rows):
    folder = root / "paired-test"
    folder.mkdir(exist_ok=True)
    edges = session([])
    edges[2]["stage"] = "update"
    metadata = dict(clock="system-relative-us", baseline="update", max_skew_us=0, errors=[])
    for name, records in (("status", rows), ("edges", edges)):
        source = root / (name + "-test")
        source.mkdir(exist_ok=True)
        raw = "\n".join(map(json.dumps, records)).encode()
        (source / "events.jsonl").write_bytes(raw)
        metadata[name + "_sha256"] = sha256(raw).hexdigest()
    (folder / "result.json").write_text(json.dumps(metadata))
    return folder


class DownloadTests(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.reference = self.root / "reference.kle3"
        package(self.reference)

    def test_full_and_partial_blocks_with_private_contents(self):
        for member, match in ((MEMBER, True), (b"X" + MEMBER[1:], False), (MEMBER[:-1] + b"X", False)):
            rows = decode(self.reference, download_frames(member))
            saved = json.dumps(rows)
            for private in ("unique-private", MEMBER[:10].hex(), "tail", "member1.bin", str(self.root)):
                self.assertNotIn(private, saved)
            summary = report.download_report(paired_folder(self.root, rows), self.reference)
            result = summary["download_comparison"]
            self.assertIs(result["bytes_match"], match)
            self.assertEqual(result["compared_bytes"], len(MEMBER))
            self.assertTrue(result["coverage_complete"])
            self.assertFalse(summary["flash_contents_verified"])

    def test_missing_failed_repeated_or_truncated_traffic_is_inconclusive(self):
        frames = download_frames(MEMBER)
        token, payload, done, _ = frames[3]
        setup = frames[2]
        cases = [
            frames[:2] + frames[8:], frames[:-2], frames[:-4] + frames[-2:],
            frames[:3] + frames[4:], frames[:8] + frames[2:8] + frames[8:],
            frames[:3] + [(token, payload, done, 1)] + frames[4:],
            frames[:3] + [(token+1, payload, done, 0)] + frames[4:],
            frames[:2] + [(setup[0], setup[1][:-1], False, 0)] + frames[3:],
            frames[:4] + frames[6:], frames + frames, download_frames(MEMBER[:-1]),
            download_frames(MEMBER+b"X"), download_frames(b"X"+MEMBER[1:])[:-4],
        ]
        for index, trace in enumerate(cases):
            with self.subTest(index=index):
                result = decode(self.reference, trace)[-1]["download_comparison"]
                self.assertFalse(result["coverage_complete"])
                self.assertIsNone(result["bytes_match"])
                self.assertTrue(result["reason"])

    def test_only_completion_status_counts(self):
        frames = download_frames(MEMBER)
        frames[2] = (*frames[2][:3], 0x40000000)
        self.assertTrue(decode(self.reference, frames)[-1]["download_comparison"]["bytes_match"])

    def test_legacy_observers_only_receive_the_original_prefix(self):
        class Observer:
            def observe_frame(self, stamp, packet, bus, device):
                self.largest = max(getattr(self, "largest", 0), len(packet))

            def observe_status(self, stamp, payload):
                pass

        activity = Observer()
        comparison = load_comparison(self.reference)
        frames = download_frames(MEMBER)
        expanded = list(capture.replies(stream(frames), 3, 9, verified_update=True, origin_us=1000000,
                                        activity=activity, comparison=comparison))
        legacy = list(capture.replies(stream(frames, 36), 3, 9, verified_update=True, origin_us=1000000))
        self.assertEqual(expanded, legacy)
        self.assertEqual(activity.largest, 36)
        self.assertTrue(comparison.result()["bytes_match"])

    def test_report_rejects_wrong_reference_missing_status_and_changed_session(self):
        rows = decode(self.reference, download_frames(MEMBER))
        folder = paired_folder(self.root, rows)
        other = self.root / "other.kle3"
        package(other, ("652",))
        with self.assertRaisesRegex(ValueError, "Different KLE3"):
            report.download_report(folder, other)
        (self.root / "status-test/events.jsonl").write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "modified session"):
            report.download_report(folder, self.reference)
        with self.assertRaises(ValueError):
            report.download_report(paired_folder(self.root, rows[:-2]+rows[-1:]), self.reference)
        del rows[-1]["download_comparison"]
        with self.assertRaisesRegex(ValueError, "No download comparison"):
            report.download_report(paired_folder(self.root, rows), self.reference)

    def test_opt_in_and_device_filter(self):
        frames = download_frames(MEMBER)
        with self.assertRaisesRegex(ValueError, "36-byte"):
            list(capture.replies(stream(frames), 3, 9, verified_update=True))
        with self.assertRaisesRegex(ValueError, "100-byte"):
            list(capture.replies(stream(frames, 36), 3, 9, comparison=load_comparison(self.reference)))
        with self.assertRaisesRegex(ValueError, "address"):
            list(capture.replies(stream(frames), 3, 8, comparison=load_comparison(self.reference)))
        with self.assertRaises(ValueError):
            prepare_comparison(self.reference, "normal", "manifest")

    def test_ambiguous_or_missing_product(self):
        for products in (("588", "716"), ("652", "652")):
            package(self.reference, products)
            with self.assertRaises(ValueError):
                load_comparison(self.reference)

    @unittest.skipUnless(archives.STOCK.exists() and archives.TRIAL.exists(), "Private archives required")
    def test_full_size_synthetic_streams_from_local_archives(self):
        for path, digest, match in ((archives.STOCK, archives.STOCK_DIGEST, True),
                                    (archives.TRIAL, archives.TRIAL_DIGEST, False)):
            rows = decode(archives.STOCK, download_frames(archives.member(path, digest)))
            self.assertEqual(report.manifestation(rows)[0]["leading_busy_idle_pairs"], 3023)
            result = rows[-1]["download_comparison"]
            self.assertEqual(result["compared_bytes"], 193412)
            self.assertIs(result["bytes_match"], match)

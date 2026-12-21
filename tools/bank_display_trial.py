"""Audit the two failed display trials and stock recoveries offline."""
from dataclasses import dataclass
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import struct
from zipfile import ZIP_STORED, ZipFile, ZipInfo

if __package__:
    from .keylab_status_report import report as status_report
else:
    from keylab_status_report import report as status_report

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out" / "bank-display"
TRIAL = OUT / "RackForge-61-DIAGNOSTIC-0.0.1.kle3"
IMAGE_SHA = "ffb96e047eaa96f90c2f76c5191081b243a1bddad20f585782a45ece41c67b96"
NAME = "RackForge_61_display__fw0_0_1_1__2026_12_20.bin"
APP = 0x08007800


@dataclass(frozen=True)
class Diagnostic:
    path: Path
    version: str
    member: str
    digest: str
    length: int
    elf_digest: str

    def manifest(self):
        return dict(version_number=self.version, date="2026_12_20", vendorid="0x1C75", method="dfu",
                    images=[dict(image_num=0, file_name=self.member, productid="652")])


ARCHIVE = Diagnostic(TRIAL, "0.0.1", NAME, IMAGE_SHA, 12052,
                     "fb4e83e5ab1a77b0fe40e9cf4402688a7b7b0f8554de8118329514954ff67022")
CANDIDATE = Diagnostic(
    OUT.parent / "bank-display-candidate" / "RackForge-61-DIAGNOSTIC-0.0.2.kle3",
    "0.0.2", "RackForge_61_display__fw0_0_2_1__2026_12_20.bin",
    "f98cc76b15a0cd54181666bc29433146ef4228ff46ec858ebf80ac07fae08cba", 12068,
    "3db92223936caf2df7c8ce092d9382f7b15deecda7f9ad72af4e65d43d7c1c11")


ENTRY_SIGNAL = Diagnostic(
    OUT.parent / "entry-signal-003" / "RackForge-61-PADS-0.0.3.kle3",
    "0.0.3", "RackForge_61_pads__fw0_0_3_1__2026_12_20.bin",
    "c58290ea13b32ea69feccc71d25ac9b1fc4b516b44e6d307d8cd14708a676867", 4300,
    "0c9d03a6d8b8b1387311b7699de7bde4717947f699c351613c74d42bb1a12313")


GPIO_DISPLAY = Diagnostic(
    OUT.parent / "gpio-display-004" / "RackForge-61-LCD-0.0.4.kle3",
    "0.0.4", "RackForge_61_gpio__fw0_0_4_1__2026_12_20.bin",
    "722f415d653525ca9cefa01bcdd24da4d1cd244875cffc616f8451b1d16f346b", 2884,
    "6193280971c1db261896cf46a056c4e54036127de4c4c670e860f94e9725a029")


USB_ENTRY = Diagnostic(
    OUT.parent / "usb-entry-005" / "RackForge-61-USB-0.0.5.kle3",
    "0.0.5", "RackForge_61_usb__fw0_0_5_1__2026_12_20.bin",
    "8d0e46ad6856b91e64290aa952d9a9279e47544c4f3e6a91161aa09485283697", 5608,
    "5862c80c1b89d73ca8830d388e31ba41a0fcf43689fc6a113887189047175df7")


PORT_PULSE = Diagnostic(
    OUT.parent / "port-pulse-007" / "RackForge-61-PULSE-0.0.7.kle3",
    "0.0.7", "RackForge_61_pulse__fw0_0_7_1__2026_12_20.bin",
    "2d63590b5868268a820cbf80315ca64c43613bcd876f2299e0d4507830d3546c", 832,
    "f27d6aef9438624d0f487ff45eb84e274f7339a4e967b39111125e127d86447b")


ENTRY_DELAY = Diagnostic(
    OUT.parent / "entry-delay-008" / "RackForge-61-DELAY-0.0.8.kle3",
    "0.0.8", "RackForge_61_delay__fw0_0_8_1__2026_12_20.bin",
    "fca8a1f51cb0c8fab8c36cd9b11c37425bf5d0355210861c046deecf320cfe19", 840,
    "51b2c7ab29a0ac99c2ad9eaceadf9acadf88e62b61689f2bdd1f108228319d8a")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def verified_probe(build=ARCHIVE):
    require(build in (ARCHIVE, CANDIDATE, ENTRY_SIGNAL, GPIO_DISPLAY, USB_ENTRY, PORT_PULSE, ENTRY_DELAY), "Unreviewed build")
    data = (build.path.parent / "probe.bin").read_bytes()
    require(sha256(data).hexdigest() == build.digest and len(data) == build.length, "Different probe")
    vectors = struct.unpack_from("<48I", data)
    require(vectors[0] == 0x20024000 and all(vectors[i] for i in (1, 2, 3, 24)), "Vectors")
    require(all(v & 1 and APP + 192 <= (v & ~1) < APP + len(data) for v in vectors[1:] if v),
            "Vector outside probe")
    elf = (build.path.parent / "probe.elf").read_bytes()
    require(sha256(elf).hexdigest() == build.elf_digest, "Different ELF")
    start = struct.unpack_from("<I", elf, 28)[0]
    size, count = struct.unpack_from("<HH", elf, 42)
    flat = bytearray()
    for i in range(count):
        kind, pos, _, address, length, *_ = struct.unpack_from("<8I", elf, start + i * size)
        if kind == 1 and length:
            require(address == APP + len(flat), "ELF discontinuity")
            flat.extend(elf[pos:pos + length])
    require(data == flat and APP + len(data) < 0x08037000, "Wrong ELF extent")
    return data


def prepare(build=ARCHIVE):
    payload = verified_probe(build)
    # One independent lab image. Unknown variable byte left zero, constant
    # byte retained. No claims about the loader's interpretation of either.
    header = bytearray(64)
    struct.pack_into("<HHHIBBII", header, 0, 0x1C75, 652, 0, len(payload), 0, 1, APP, 0x0803FFF7)
    header[63] = -sum(header[:63]) & 255
    stream = BytesIO()
    with ZipFile(stream, "w", compression=ZIP_STORED) as z:
        for name, blob in [("info.json", json.dumps(build.manifest(), indent=4).encode("ascii")),
                           (build.member, header + payload)]:
            entry = ZipInfo(name, (2026, 12, 20, 0, 0, 0))
            entry.create_system = 0
            z.writestr(entry, bytes(blob))
    return stream.getvalue()


def verify(data, build=ARCHIVE):
    with ZipFile(BytesIO(data)) as z:
        require(z.namelist() == ["info.json", build.member] and z.testzip() is None, "Container")
        require(all(i.compress_type == ZIP_STORED for i in z.infolist()), "Compression")
        require(json.loads(z.read("info.json")) == build.manifest(), "Target or version")
        member = z.read(build.member)
    require(member[64:] == verified_probe(build), "Payload")
    require(int.from_bytes(member[2:4], "little") == 652 and member[:2] == bytes.fromhex("751c"),
            "Wrong model")
    require(int.from_bytes(member[6:10], "little") == len(member)-64 and
            int.from_bytes(member[12:16], "little") == APP and sum(member[:64]) % 256 == 0,
            "Member consistency")
    require(data == prepare(build), "Unexpected trial contents")
    return dict(package=build.path.name, sha256=sha256(data).hexdigest(), version=build.version,
                model="KeyLab Essential 61 mk3", payload_sha256=build.digest, bytes=len(data),
                application_bytes=len(member)-64, application_end_exclusive=hex(APP+len(member)-64),
                experimental=True, field_0a_0b="00 01, meaning unknown",
                reserved_region_protection="unknown", erase_scope="unknown",
                loader_acceptance="unknown", official_image=False)


SESSIONS = {
    ARCHIVE: ("af96e4375b954810aeb354008cee10ff61198e2ac064667fc70fdd9dbbc9ecd1", [
        ("diagnostic", "b46d3a5116fc", "82adf085f29d77c800e8ef40941cabe678145c0b21e93b405acb47afdb61200c", "update"),
        ("recovery", "c040f795a1cd", "162e52c8714639b4826ed6ea41a6f5b4c564f700ce76905e4851fb92a66726e2", "normal"),
    ]),
    CANDIDATE: ("25306d05084ec4897f2b41dbcf2be2e5e85c4b4f39c4be3d98bc94c14c14eda7", [
        ("diagnostic", "69b6306e6055", "c83fca3905481d451cc6e807886be4625e42627a3cbcfda8aef82027d420b7a9", "update"),
        ("recovery", "13fd07a6d367", "e8b0f5a1a1a7b71b3acaef34e8f6655be64e70f98d0e8286490cceb1562d051b", "normal"),
    ]),
}


def inspect(build=ARCHIVE):
    report = verify(build.path.read_bytes(), build)
    digest, sessions = SESSIONS[build]
    require(report["sha256"] == digest, "Different trial archive")
    for key, session, fingerprint, mode in sessions:
        path = OUT.parent / ("status-" + session) / "events.jsonl"
        row = status_report(path)
        require(row["trace_sha256"] == fingerprint, "Different session")
        last = row["last_getstatus"]["time_us"]
        reads = [r["time_us"] for r in map(json.loads, path.read_bytes().splitlines())
                 if r["event"] == "calibrated" and r.get("time_us", 0) > last]
        require(reads, "Missing language descriptor observation")
        report[key] = dict(trace_sha256=fingerprint, replies=row["total_replies"],
                           next_language_reply_us=reads[0] - last,
                           status_codes=row["status_codes"], busy_idle_pairs=row["leading_busy_idle_pairs"],
                           last_reply=row["last_getstatus"]["reply_hex"],
                           first_status_us=row["longest_getstatus"]["duration_us"],
                           separately_observed_usb_mode=mode)
        require(row["longest_getstatus"]["ordinal"] == 1, "Unexpected timing")
    report.update(flash_ready=False, outcome="FAILED - remained in update mode",
                  application_execution="unconfirmed", recovery_result="Official 1.2.1 booted",
                  usb_mode_source="Separate same-port hub descriptor checks, not inferred from DFU")
    return report


if __name__ == "__main__":
    for build in SESSIONS:
        report = inspect(build)
        (build.path.parent / "trial.json").write_text(json.dumps(report, indent=2) + "\n", encoding="ascii")
        print(build.path)
        print(json.dumps(report, indent=2))

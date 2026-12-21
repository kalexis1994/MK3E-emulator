"""Windows USBHUB3 events for one KeyLab port. No USB handle or raw ETL."""
import ctypes as c
import json
from pathlib import Path
import re
import runpy
import struct
import sys
import uuid

PROVIDER = uuid.UUID("ac52ad17-cc01-4f85-8df5-4dce4333c99b").bytes_le
EVENTS = {6, 43, 60, 61, 100, 160, 162, 197}
NORMAL = bytes.fromhex("12 01 00 02 00 00 00 40 75 1c 8c 02 01 12 01 02 03 01")
UPDATE = bytes.fromhex("12 01 00 02 00 00 00 40 75 1c 8c 02 00 02 01 02 03 01")
RF05 = bytes.fromhex("12 01 00 02 00 00 00 40 09 12 01 00 05 00 01 02 00 01")
# Windows x64 USBHUB3 v0 event 197 through fid_PortNumber, with no trailing hub data.
FAILURE_PREFIX = struct.Struct("<QI6sIIII")
# This shared in-house test ID needs a second check of the interface layout.
SMALL_LAB = bytes.fromhex("12 01 00 02 00 00 00 40 09 12 01 00 00 01 01 02 00 01")
PROFILES = {NORMAL: "normal", UPDATE: "update", RF05: "rf05_candidate", SMALL_LAB: "small_lab_candidate"}
LIMIT = 600


def device_stage(data):
    # Events 6/43 start with two handles and the port, then two UTF-16 strings.
    # Skip them without decoding or storing names, paths or serial numbers.
    offset = 20
    for _ in range(2):
        while offset + 2 <= len(data) and data[offset:offset+2] != b"\0\0":
            offset += 2
        offset += 2
    descriptor = data[offset:offset+18]
    if len(descriptor) != 18:
        return "incomplete"
    return PROFILES.get(descriptor, "other")


class FailedEnumeration:
    """Join event 197 to failed event 61 on the bound port, in either order."""
    def __init__(self):
        self.failed_device = None
        self.candidates = {}

    def observe(self, data, port):
        device, _, revision, _, _, _, number = FAILURE_PREFIX.unpack_from(data)
        if not device or number != port:
            return
        for descriptor, profile in PROFILES.items():
            if revision == descriptor[8:14]:
                self.candidates.setdefault(device, set()).add(profile)

    def match(self):
        identities = self.candidates.get(self.failed_device, set())
        if len(identities) == 1:
            return next(iter(identities))
        return None


class PortMonitor:
    def __init__(self, port, write, baseline="normal"):
        if baseline not in ("normal", "update"):
            raise ValueError("Unknown initial mode")
        self.baseline = baseline
        self.port = port
        self.write = write
        self.hub = None
        self.bad = 0
        self.samples = 0
        self.ambiguous = False
        self.failure = None

    def health(self):
        return dict(event="health", bound=self.hub is not None and not self.ambiguous,
                    samples=self.samples, short=self.bad)

    def receive(self, event, version, ptr, length, stamp):
        if event in (6, 43):
            if length < 20 or c.c_uint32.from_address(ptr + 16).value != self.port:
                return
        limit = 4096 if event in (6, 43) else FAILURE_PREFIX.size if event == 197 else 24
        self.event(event, version, c.string_at(ptr, min(length, limit)), stamp)

    def report_failure(self, stamp):
        if self.failure and (profile := self.failure.match()):
            self.write(dict(event="failed_enumeration_identity", time=stamp, candidate=profile))
            self.failure = None

    def event(self, event, version, data, stamp):
        if self.ambiguous or event not in EVENTS:
            return
        if event in (6, 43):
            if version > 2 or len(data) < 20:
                return
            hub, _, port = struct.unpack_from("<QQI", data)
            if not hub or port != self.port:
                return
            stage = device_stage(data)
            if event == 6 and stage == self.baseline:
                if self.hub is not None and self.hub != hub:
                    self.ambiguous = True
                    self.bad += 1
                    self.write(dict(event="error", reason="ambiguous_port"))
                    return
                self.hub = hub
                self.write(dict(event="bound", stage=stage, time=stamp))
            elif event == 43 and hub == self.hub:
                self.failure = None
                self.write(dict(event="profile", stage=stage, time=stamp))
            return

        if event == 197:
            # This event lacks the hub identifier. Never bind by port number alone.
            if self.failure and version == 0 and len(data) >= FAILURE_PREFIX.size:
                self.failure.observe(data, self.port)
                self.report_failure(stamp)
            return

        if self.hub is None or len(data) < 8 or struct.unpack_from("<Q", data)[0] != self.hub:
            return
        sizes = {100: 16, 60: 12, 61: 24, 160: 20, 162: 20}
        if version != 0 or len(data) < sizes[event]:
            self.bad += 1
            return
        port, = struct.unpack_from("<I", data, 16 if event == 61 else 8)
        if port != self.port:
            return
        if event == 100:
            status, change = struct.unpack_from("<HH", data, 12)
            if change & 1:
                self.failure = None
            self.samples += 1
            self.write(dict(event="port", time=stamp, connected=bool(status & 1),
                            changed=bool(change & 1), reset=bool(status & 16),
                            reset_changed=bool(change & 16), enabled=bool(status & 2)))
        elif event == 60:
            self.failure = FailedEnumeration()
            self.write(dict(event="enumerating", time=stamp))
        elif event == 61:
            success = not any(data[20:24])
            self.write(dict(event="enumerated", time=stamp, success=success))
            if success:
                self.failure = None
            elif self.failure:
                self.failure.failed_device, = struct.unpack_from("<Q", data, 8)
                self.report_failure(stamp)
        else:
            self.write(dict(event="descriptor_error", time=stamp,
                            descriptor="device" if event == 160 else "configuration"))


def run(port, tag, *, origin_us=None, baseline="normal"):
    if sys.platform != "win32" or c.sizeof(c.c_void_p) != 8 or not sys.flags.isolated or not sys.flags.no_site:
        raise RuntimeError("Use Windows x64 Python with -I -S")
    capture = runpy.run_path(str(Path(__file__).with_name("windows_etw.py")))["capture"]
    directory = Path(__file__).resolve().parents[1] / "out" / ("edges-" + tag)
    directory.mkdir(exist_ok=False)
    with (directory / "events.jsonl").open("x", encoding="ascii", buffering=1) as log:
        def write(row):
            log.write(json.dumps(row, separators=(",", ":")) + "\n")

        write(dict(event="starting", time_unit="us", limit_seconds=LIMIT))
        monitor = PortMonitor(port, write, baseline)
        return capture(monitor=monitor, write=write, stop=directory / "stop", limit=LIMIT,
                       session="Port-" + tag, provider=PROVIDER, keywords=0x8001,
                       events=EVENTS, ids=EVENTS, origin_us=origin_us)


if __name__ == "__main__":
    if len(sys.argv) != 3 or not re.fullmatch("[0-9]{1,3}", sys.argv[1]) or not 1 <= int(sys.argv[1]) <= 255 \
            or not re.fullmatch("[a-f0-9]{12}", sys.argv[2]):
        raise SystemExit("Expected hub port and a fresh 12-digit hexadecimal session tag")
    raise SystemExit(run(int(sys.argv[1]), sys.argv[2]))

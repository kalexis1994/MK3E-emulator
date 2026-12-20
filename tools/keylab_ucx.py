"""Bounded Windows x64 UCX monitor. Run isolated with python -I -S.

No USB or MCC handles. No raw ETL. The optional status mode stores only
standard DFU state/status responses in addition to the header metadata.
The caller must validate the device on that hub path before and after update.
"""
import ctypes as c
import json
from pathlib import Path
import re
import struct
import sys
import threading
import time
import uuid

UCX = uuid.UUID("36da592d-e43a-4e28-af6f-4bc57c5a11e8").bytes_le
OUT = Path(__file__).resolve().parents[1] / "out"
# Windows x64 USB-UCX manifest. Events 22 and 25 v0 include counted data.
RUNDOWN_DEFAULT = 0x8000 | 0x01
WITH_DATA = {22, 25}
CONTROL = {20, 21, 23, 24, *range(34, 63)} | WITH_DATA
STOP = {21, 24} | WITH_DATA
UPDATE_CONFIG = bytes.fromhex("09 02 1b 00 01 01 02 80 32 09 04 00 00 00 fe 01 02 06 09 21 0b ff 00 40 00 1a 01")
LIMIT = 20 * 60


class Monitor:
    def __init__(self, topology, write, status_mode=False):
        self.pci, self.ports = topology[:3], topology[3:]
        self.write = write
        self.hubs = {}
        self.controller = None
        self.device = None
        self.bad = 0
        self.count = 0
        self.matches = 0
        self.seen = {}
        self.status_mode = status_mode
        self.update = False
        self.replies = 0
        self.missing = 0

    def response(self, row, read, value, index):
        """Inspect only allowlisted, completed IN traffic on the bound port."""
        if row["direction"] != "in" or row["stage"] != "complete" or row["usb_status"]:
            return
        kind, size = row["event"], row["size"]
        if kind == "configuration" and size == len(UPDATE_CONFIG):
            self.update = read is not None and read(size) == UPDATE_CONFIG
            row["update_config_match"] = self.update
        elif kind == "language_list" and size == 4 and index == 0:
            # Check only the public descriptor format. Do not save any strings.
            row["calibrated"] = read is not None and read(size)[:2] == b"\x04\x03"
        elif kind == "class" and self.update and value == 0 and index == 0:
            expected = {3: 6, 5: 1}.get(row["request"])
            if expected is None:
                return
            reply = read(expected) if read and size == row["requested"] == expected else b""
            if len(reply) == expected:
                row["dfu_reply"] = reply.hex()
                self.replies += 1
            else:
                self.missing += 1

    def event(self, event, version, data, stamp, read=None):
        if event in (3, 8) and version == 0 and len(data) >= 24:
            controller, _, bus, device, function = struct.unpack_from("<QIIII", data)
            if (bus, device, function) == self.pci:
                self.controller = controller
                self.write(dict(event="controller", time=stamp))
                for root, dev in self.hubs:
                    if root == controller:
                        self.device = dev
                        self.write(dict(event="attached", time=stamp))
            return
        if event in (5, 14, 15) and version == 0 and len(data) >= 56:
            controller, _, device, _, depth, *chain = struct.unpack_from("<QQQII6I", data)
            if not 0 < depth <= 6 or tuple(chain[:depth]) != self.ports:
                return
            if event == 15:
                self.hubs.pop((controller, device), None)
                if (controller, device) == (self.controller, self.device):
                    self.update = False
                    self.write(dict(event="detached", time=stamp))
                    self.device = None
                return
            self.hubs[(controller, device)] = []
            if controller == self.controller:
                self.update = False
                self.device = device
                self.write(dict(event="attached", time=stamp))
            return

        if event not in CONTROL or version not in (0, 1) or len(data) < 16:
            return
        key = struct.unpack_from("<QQ", data)
        if key != (self.controller, self.device):
            return
        self.seen[event] = self.seen.get(event, 0) + 1
        if len(data) < 176:
            self.bad += 1
            return
        # Manifest fields through SetupPacket, in 64-bit pointer layout.
        bm, req, value, index, length = struct.unpack_from("<BBHHH", data, 168)
        size, = struct.unpack_from("<I", data, 76)
        status, = struct.unpack_from("<I", data, 44)
        stage = "complete" if event in STOP else "submit"
        # Filter to standard descriptor reads and class/interface transfers.
        # Exclude arbitrary vendor requests and all descriptor string indices.
        if bm == 128 and req == 6 and value in (256, 512):
            category = "configuration" if value == 512 else "device"
        elif bm == 128 and req == 6 and value == 768:
            category = "language_list"
        elif bm in (0x21, 0xa1) and index == 0:
            category = "class"
        else:
            return
        self.count += 1
        if category == "class":
            self.matches += 1
        row = dict(event=category, time=stamp, stage=stage,
                   direction="in" if bm & 128 else "out",
                   request=req, requested=length, size=size, usb_status=status)
        if self.status_mode:
            reader = read if event in WITH_DATA and version == 0 else None
            self.response(row, reader, value, index)
        self.write(row)


def enable_filtered(api, handle, guid, keywords, status_mode):
    """Windows x64 ENABLE_TRACE_PARAMETERS v2 with an event ID allowlist."""
    params = None
    if status_mode:
        # Limit what the session receives to UCX topology/control events.
        # Exclude bulk, interrupt and isochronous transfers from the session.
        ids = sorted({3, 5, 8, 14, 15, 20, 21, 22, 23, 24, 25, 34, 53})
        event_filter = c.create_string_buffer(struct.pack("<BBH" + "H"*len(ids), 1, 0, len(ids), *ids))
        descriptor = c.create_string_buffer(struct.pack("<QII", c.addressof(event_filter),
                                                         4 + 2*len(ids), 0x80000200))
        params = c.create_string_buffer(48)
        c.c_uint32.from_buffer(params, 0).value = 2
        c.c_void_p.from_buffer(params, 32).value = c.addressof(descriptor)
        c.c_uint32.from_buffer(params, 40).value = 1
    return api.EnableTraceEx2(handle, c.byref(guid), 1, 5, c.c_uint64(keywords),
                              c.c_uint64(0), 0, params)


def run(ports, tag, status_mode=False):
    if sys.platform != "win32" or c.sizeof(c.c_void_p) != 8:
        raise RuntimeError("Windows x64 required")
    if not sys.flags.isolated or not sys.flags.no_site:
        raise RuntimeError("Run isolated with -I -S")
    directory = OUT / ("ucx-" + tag)
    stop = directory / "stop"
    directory.mkdir(exist_ok=False)
    with (directory / "headers.jsonl").open("x", encoding="ascii", buffering=1) as dest:
        def write(row):
            dest.write(json.dumps(row, separators=(",", ":")) + "\n")

        monitor = Monitor(ports, write, status_mode)
        api = c.WinDLL("advapi32", use_last_error=True)
        handle = c.c_uint64()
        props = (c.c_uint32 * 512)()
        # EVENT_TRACE_PROPERTIES with space for the session name.
        props[0], props[10], props[11] = c.sizeof(props), 2, 0x20000
        props[12], props[13], props[14] = 64, 8, 64
        props[16], props[17], props[29] = 0x100, 1, 120  # real-time only
        name = "KeyLab-Ucx-" + tag
        logfile = c.create_string_buffer(448)  # EVENT_TRACE_LOGFILEW, x64
        logger = c.create_unicode_buffer(name)
        c.c_void_p.from_buffer(logfile, 8).value = c.addressof(logger)
        c.c_uint32.from_buffer(logfile, 28).value = 0x10000100
        first = [None]
        errors = []

        @c.WINFUNCTYPE(None, c.c_void_p)
        def receive(record):
            try:
                if c.string_at(record + 24, 16) != UCX:
                    return
                event = c.c_uint16.from_address(record + 40).value
                if event not in CONTROL and event not in (3, 5, 8, 14, 15):
                    return
                version = c.c_uint8.from_address(record + 42).value
                length = c.c_uint16.from_address(record + 86).value
                ptr = c.c_void_p.from_address(record + 96).value
                if not ptr or not length:
                    return
                ticks = c.c_int64.from_address(record + 16).value
                if first[0] is None:
                    first[0] = ticks
                # Defer any data read until after topology and request filtering.
                def read(expected):
                    if length < 182 + expected or c.c_uint32.from_address(ptr + 176).value:
                        return b""
                    if c.c_uint16.from_address(ptr + 180).value != expected:
                        return b""
                    return c.string_at(ptr + 182, expected)

                data = c.string_at(ptr, min(length, 56 if event < 20 else 176))
                monitor.event(event, version, data, (ticks - first[0]) // 10, read)
            except Exception as ex:
                if not errors:
                    errors.append(type(ex).__name__)

        c.c_void_p.from_buffer(logfile, 424).value = c.cast(receive, c.c_void_p).value
        api.OpenTraceW.restype = c.c_uint64
        trace = None
        worker = None
        write(dict(event="starting", limit_seconds=LIMIT, time_unit="us", dfu_status_mode=status_mode))
        result = api.StartTraceW(c.byref(handle), name, c.byref(props))
        if result:
            write(dict(event="error", operation="StartTrace", code=result))
            return 1
        try:
            trace = c.c_uint64(api.OpenTraceW(c.byref(logfile)))
            if trace.value == 0xffffffffffffffff:
                write(dict(event="error", operation="OpenTrace", code=c.get_last_error()))
                return 1
            def consume():
                result = api.ProcessTrace(c.byref(trace), 1, None, None)
                if result:
                    errors.append("ProcessTrace-" + str(result))
            worker = threading.Thread(target=consume, daemon=True)
            worker.start()
            guid = c.create_string_buffer(UCX)
            keywords = RUNDOWN_DEFAULT | (0x100 if status_mode else 0x40)
            result = enable_filtered(api, handle, guid, keywords, status_mode)
            if result:
                write(dict(event="error", operation="EnableTraceEx2", code=result))
                return 1
            write(dict(event="ready"))
            deadline = time.monotonic() + LIMIT
            next_status = 0
            while time.monotonic() < deadline and not stop.exists() and worker.is_alive() and not errors:
                now = time.monotonic()
                if now >= next_status:
                    write(dict(event="health", port_candidates=len(monitor.hubs),
                               bound=monitor.controller is not None, attached=monitor.device is not None,
                               controls=monitor.count, interface_controls=monitor.matches, short=monitor.bad,
                               control_types=dict(monitor.seen), update=monitor.update,
                               replies=monitor.replies, missing=monitor.missing))
                    next_status = now + 5
                time.sleep(.25)
        finally:
            result = api.ControlTraceW(handle, None, c.byref(props), 1)
            if worker:
                worker.join(4)
            if trace and trace.value != 0xffffffffffffffff:
                api.CloseTrace(trace)
            write(dict(event="stopped", code=result, events_lost=props[22],
                       realtime_buffers_lost=props[25], errors=errors, short=monitor.bad))
    return int(bool(errors or result))


if __name__ == "__main__":
    if sys.argv[3:] not in ([], ["--dfu-status"]) or len(sys.argv) < 3 \
            or not re.fullmatch(r"\d{1,3}(?:\.\d{1,3}){3,8}", sys.argv[1]) \
            or not re.fullmatch("[a-f0-9]{12}", sys.argv[2]):
        raise SystemExit("Expected PCI bus.device.function, port chain and unique session tag")
    raise SystemExit(run(tuple(map(int, sys.argv[1].split("."))), sys.argv[2], len(sys.argv) == 4))

"""Bounded USB timing and control metadata during enumeration or after a DFU reply."""
from struct import Struct

BASE_HEADER = Struct("<HQIHBHHBBI")
SETUP = Struct("<BBHHH")
PUBLIC_REQUESTS = {
    (0x21, 0): "DFU_DETACH",
    (0x21, 1): "DFU_DNLOAD",
    (0x21, 4): "DFU_CLRSTATUS",
    (0x21, 6): "DFU_ABORT",
    (0xA1, 3): "DFU_GETSTATUS",
    (0xA1, 5): "DFU_GETSTATE",
    (0x80, 6): "GET_DESCRIPTOR",
    (0x80, 0): "GET_STATUS",
    (0x81, 10): "GET_INTERFACE",
    (0x01, 11): "SET_INTERFACE",
}
APP_MODE_LABEL = "ARTURIA_APP_MODE_CANDIDATE"
LIMIT_US = 2_000_000
MAX_EVENTS = 256
TRIGGERS = {"manifest": "000100000700", "idle": "000000000200"}


def public_control_name(setup):
    """Classify public setup fields without recording values or string contents."""
    kind, request, value, index, length = setup
    if (kind, request) == (0x80, 6):
        if value >> 8 == 3:
            return {0: "languages", 0xee: "os_string"}.get(value & 255, "string")
        return {1: "device", 2: "configuration", 6: "qualifier", 15: "bos"}.get(
            value >> 8, "other_descriptor")
    if (kind, request, value, index, length) == (0x21, 0xf3, 0, 0, 0):
        return APP_MODE_LABEL
    if (kind, request) == (0, 9):
        return "set_configuration"
    return PUBLIC_REQUESTS.get((kind, request), "other") if index == 0 else "other"


class EnumerationWindow:
    """Address-filtered control metadata. Retain neither payloads nor IRP identifiers."""
    def __init__(self):
        self.pending = {}
        self.result = dict(trigger="enumeration", controls=[], overflow=False, unmatched=0)

    def observe_status(self, stamp, payload):
        """Manual boot monitoring is active immediately, without a DFU trigger."""

    def observe_frame(self, stamp, packet, bus, device):
        if len(packet) < BASE_HEADER.size:
            raise ValueError("Short USBPcap header")
        header, token, status, _, info, root, address, ep, kind, size = BASE_HEADER.unpack_from(packet)
        if (root, address) != (bus, device):
            raise ValueError("Unexpected USB address")
        if kind != 2 or ep & 127 or header != 28 or len(packet) < header:
            return
        controls = self.result["controls"]
        if info == 0 and packet[27] == 0:
            if len(controls) >= MAX_EVENTS:
                self.result["overflow"] = True
                return
            if token in self.pending or len(packet) < 36 or size < 8:
                raise ValueError("Ambiguous control setup")
            setup = SETUP.unpack_from(packet, header)
            record = dict(submitted_us=stamp, request=public_control_name(setup),
                          direction="in" if setup[0] & 128 else "out", requested=setup[4])
            controls.append(record)
            self.pending[token] = record
        elif info == 1 and packet[27] == 3:
            record = self.pending.pop(token, None)
            if record is None:
                self.result["unmatched"] += 1
                return
            if stamp < record["submitted_us"]:
                raise ValueError("Control completion before setup")
            record.update(completed_us=stamp, returned=size, usb_status=f"0x{status:08x}")


class ActivityWindow:
    def __init__(self, trigger):
        self.expected = TRIGGERS[trigger]
        self.enumeration = EnumerationWindow() if trigger == "manifest" else None
        self._pending = {}
        self.result = dict(trigger=trigger, origin_us=None, limit_us=LIMIT_US,
                           overflow=False, frames=[])
        if self.enumeration is not None:
            self.result["app_mode_candidates"] = []
            self.result["control_metadata"] = self.enumeration.result

    def observe_status(self, stamp, payload):
        if self.result["origin_us"] is None and payload.hex() == self.expected:
            self.result["origin_us"] = stamp

    def observe_frame(self, stamp, packet, bus, device):
        origin = self.result["origin_us"]
        if origin is None or stamp - origin > LIMIT_US:
            return
        if len(packet) < BASE_HEADER.size:
            raise ValueError("Short USBPcap base header in activity window")
        header, token, status, _, info, root, address, endpoint, kind, size = BASE_HEADER.unpack_from(packet)
        if (root, address) != (bus, device) or info not in (0, 1) or header < BASE_HEADER.size:
            raise ValueError("Unexpected USBPcap header in activity window")
        frames = self.result["frames"]
        offset = stamp - origin
        if offset < 0 or (frames and offset < frames[-1]["offset_us"]):
            raise ValueError("Unordered activity window")
        if len(frames) >= MAX_EVENTS:
            self.result["overflow"] = True
            return
        if self.enumeration is not None:
            self.enumeration.observe_frame(offset, packet, bus, device)
        phase = "submit" if not info else ("failed" if status else "complete")
        control = kind == 2 and endpoint & 127 == 0
        if control and header == 28 and len(packet) >= header:
            if not info and packet[27] == 0 and len(packet) >= header + SETUP.size:
                self.observe_setup(token, packet, offset, size)
            elif info and packet[27] == 3 and token in self._pending:
                self._pending.pop(token).update(completed_us=offset, phase=phase)
        frames.append(dict(offset_us=offset, phase=phase, control_ep0=control))

    def observe_setup(self, token, packet, offset, size):
        if token in self._pending:
            raise ValueError("Ambiguous control request")
        request_type, request, value, index, length = SETUP.unpack_from(packet, 28)
        candidate = (self.result["trigger"] == "manifest" and size == SETUP.size
                     and (request_type, request, value, index, length) == (0x21, 0xF3, 0, 0, 0))
        first = not self.result["frames"]
        if not (first or candidate):
            return
        label = PUBLIC_REQUESTS.get((request_type, request), "other") if index == 0 else "other"
        record = dict(request=APP_MODE_LABEL if candidate else label, submitted_us=offset,
                      family=("standard", "class", "vendor", "reserved")[(request_type >> 5) & 3],
                      direction="in" if request_type & 128 else "out")
        if first:
            self.result["first_control"] = record
        if candidate:
            self.result["app_mode_candidates"].append(record)
        self._pending[token] = record

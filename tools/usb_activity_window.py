"""Bounded timing metadata for the selected address after a DFU reply. No payloads."""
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


class ActivityWindow:
    def __init__(self, trigger):
        self.expected = TRIGGERS[trigger]
        self._pending = {}
        self.result = dict(trigger=trigger, origin_us=None, limit_us=LIMIT_US,
                           overflow=False, frames=[])
        if trigger == "manifest":
            self.result["app_mode_candidates"] = []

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

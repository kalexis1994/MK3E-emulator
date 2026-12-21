"""Bounded timing metadata for the selected address after a DFU reply. No payloads."""
from struct import Struct

BASE_HEADER = Struct("<HQIHBHHBBI")
LIMIT_US = 2_000_000
MAX_EVENTS = 256
TRIGGERS = {"manifest": "000100000700", "idle": "000000000200"}


class ActivityWindow:
    def __init__(self, trigger):
        self.expected = TRIGGERS[trigger]
        self.result = dict(trigger=trigger, origin_us=None, limit_us=LIMIT_US,
                           overflow=False, frames=[])

    def observe_status(self, stamp, payload):
        if self.result["origin_us"] is None and payload.hex() == self.expected:
            self.result["origin_us"] = stamp

    def observe_frame(self, stamp, packet, bus, device):
        origin = self.result["origin_us"]
        if origin is None or stamp - origin > LIMIT_US:
            return
        if len(packet) < BASE_HEADER.size:
            raise ValueError("Short USBPcap base header in activity window")
        header, _, status, _, info, root, address, endpoint, kind, _ = BASE_HEADER.unpack_from(packet)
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
        frames.append(dict(offset_us=offset, phase=phase, control_ep0=kind == 2 and endpoint & 127 == 0))

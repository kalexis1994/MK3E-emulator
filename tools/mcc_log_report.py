"""Extract only recognized update landmarks from a local MCC log. Never echo raw messages."""
import argparse
import json
from pathlib import Path
import re

if __package__:
    from .dfu_timing import fixture
else:
    from dfu_timing import fixture

EVENTS = ("started", "closed", "burn_started", "progress", "stalled", "poll_exit", "burn_completed", "burn_error")
LANDMARKS = fixture("mcc-log-landmarks")["messages"]
EXIT_LABELS = {state["mcc"]: state["label"] for state in fixture("mcc-update-flow")["progress"]["states"]
               if state["mcc"] in (5, 6, 7)}
LINE = re.compile(r"^\s*\|\s*(\d{1,12})\s*\|\s*T\s*\d+\s*\|\s*(\w+)\s*\|\s*(\w+)\s*\|\s*(.*)$")


def parse_event(fields):
    elapsed, category, level, message = fields.groups()
    for kind, marker in zip(EVENTS, LANDMARKS, strict=True):
        if (category, level) != (marker["category"], marker["level"]):
            continue
        prefix = marker["prefix"]
        if not message.startswith(prefix):
            continue
        event = dict(elapsed_ms=int(elapsed), kind=kind)
        if kind == "poll_exit":
            code = message[len(prefix):].strip()
            if code not in ("5", "6", "7"):
                raise ValueError("Unexpected MCC poll exit")
            event.update(mcc_state=int(code), label=EXIT_LABELS[int(code)])
        return event
    return None


def summarize(lines):
    markers = []
    progress_samples = 0
    usb_messages = 0
    for line in lines:
        fields = LINE.fullmatch(line.rstrip())
        if not fields:
            continue
        if fields[2] == "usb":
            usb_messages += 1
        event = parse_event(fields)
        if event is None:
            continue
        if event["kind"] == "progress":
            progress_samples += 1
        else:
            markers.append(event)
    if not progress_samples and not markers:
        raise ValueError("No recognizable MCC log markers")
    return dict(clock="relative_ms", progress_samples=progress_samples, markers=markers,
                usb_log_lines=usb_messages,
                usb_clock_offset_us=None, application_entered=None, bootloader_rejected=None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    with args.log.open(encoding="utf-8-sig", errors="replace") as stream:
        print(json.dumps(summarize(stream), indent=2))

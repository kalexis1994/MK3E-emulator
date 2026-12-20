"""Check a saved KeyLab USBPcap status log offline. No device access."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
from statistics import median

if __package__:
    from .keylab_status import decode_reply
else:
    from keylab_status import decode_reply


def summarize(rows):
    events = [r.get("event") for r in rows]
    if (events[:2] != ["starting", "listening"] or rows[0].get("calibration_only") is not False
            or events[-1] != "stopped" or "error" in events):
        raise ValueError("Incomplete session, calibration only or capture error")
    calibrated = False
    replies = []
    previous = 0
    for row in rows[2:-1]:
        kind = row["event"]
        if kind == "calibrated":
            calibrated = True
            continue
        if not calibrated:
            raise ValueError("Missing calibration")
        fields = decode_reply(kind, bytes.fromhex(row["reply_hex"]))
        if any(row.get(k) != v for k, v in fields.items()):
            raise ValueError("Decoded fields differ from the observed bytes")
        duration, end = row["duration_us"], row["time_us"]
        if duration < 0 or end - duration < previous:
            raise ValueError("Nonsequential transfer timing")
        previous = end
        replies.append(row)
    if rows[-1].get("replies") != len(replies) or rows[-1].get("frames", 0) < 2 * len(replies):
        raise ValueError("Monitor counts disagree")
    states = [r["state"] for r in replies if r["event"] == "GETSTATE"]
    status = [r for r in replies if r["event"] == "GETSTATUS"]
    if not states or not status or replies[0]["event"] != "GETSTATE":
        raise ValueError("Expected an initial state and status observations")
    slowest = max(status, key=lambda r: r["duration_us"])
    # Count only adjacent busy/idle pairs in the observed prefix. A histogram
    # alone would also match a trace with replies missing or reordered.
    pairs = 0
    for left, right in zip(status[::2], status[1::2]):
        if (left["state"], right["state"]) != (4, 5):
            break
        pairs += 1
    return {
        "scope": "Device status replies only. No outbound payloads or boot verification.",
        "total_replies": len(replies),
        "getstate": states,
        "getstatus_count": len(status),
        "leading_busy_idle_pairs": pairs,
        "status_codes": dict(Counter(str(r["status"]) for r in status)),
        "states": dict(Counter(str(r["state"]) for r in status)),
        "poll_ms": dict(Counter(str(r["poll_ms"]) for r in status)),
        "reply_counts": dict(Counter(r["reply_hex"] for r in status)),
        "median_duration_us": median(r["duration_us"] for r in status),
        "longest_getstatus": dict(ordinal=status.index(slowest) + 1, **slowest),
        "last_getstatus": status[-1],
        "custom_firmware_acceptance": "unknown",
        "flash_ready": False,
    }


def report(path):
    data = path.read_bytes()
    return dict(summarize([json.loads(line) for line in data.splitlines()]),
                trace_sha256=sha256(data).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    print(json.dumps(report(args.log), indent=2))

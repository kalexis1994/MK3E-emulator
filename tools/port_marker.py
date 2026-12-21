"""Offline candidate recognizer. A timing match never proves CPU execution."""
import argparse
import json
from pathlib import Path

if __package__:
    from .port_edge_report import require, validate_session
else:
    from port_edge_report import require, validate_session

# Independent host expectation in microseconds. Tolerances are experimental.
INTERVALS = (30_000, 250_000, 60_000, 350_000, 30_000, 250_000, 30_000, 350_000, 60_000)


def matches(events):
    changes = []
    for event in events:
        if event.get("event") != "port" or any(event.get(k) for k in ("reset", "reset_changed", "enabled")):
            return False
        if event.get("changed") is True:
            if event.get("connected") is not (len(changes) % 2 == 0):
                return False
            changes.append(event["time"])
        elif not changes or event.get("connected") is not (len(changes) % 2 == 1):
            return False
    if len(changes) != len(INTERVALS) + 1:
        return False
    return all(abs((end - start) - target) <= target // 8
               for start, end, target in zip(changes[:-1], changes[1:], INTERVALS, strict=True))


def candidate_windows(events):
    # A disconnect must precede each isolated candidate. A reset, retry,
    # enumeration or descriptor event in the pulse train breaks the match.
    edges = [i for i, event in enumerate(events) if event["event"] == "port" and event["changed"]]
    candidates = []
    for pos in range(1, len(edges) - len(INTERVALS)):
        if events[edges[pos - 1]]["connected"] is not False:
            continue
        start, end = edges[pos], edges[pos + len(INTERVALS)]
        if matches(events[start:end + 1]):
            candidates.append(events[start]["time"])
    return candidates


def inspect(path, simulated=False):
    data = path.read_bytes()
    if simulated:
        report = json.loads(data)
        if report.get("version") in ("0.0.7", "0.0.8"):
            model, timing = report, "modeled_systick_us"
        else:
            model, timing = report["attachment_probe"]["port_marker"], "synthetic_us"
        require(model["source"] == "unicorn" and model["timing"] == timing, "Missing model labels")
        result = dict(source="unicorn", timing=timing, synthetic_match=matches(model["events"]))
    else:
        events = validate_session([json.loads(line) for line in data.splitlines()])
        result = dict(source="usbhub3", candidate_start_us=candidate_windows(events))
    return dict(result, physical_marker_verified=False, application_entered=None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path)
    parser.add_argument("--simulated", action="store_true")
    args = parser.parse_args()
    print(json.dumps(inspect(args.path, args.simulated), indent=2))

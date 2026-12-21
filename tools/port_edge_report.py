"""Check a completed USBHUB3 calibration against independently verified hub modes."""
import argparse
from hashlib import sha256
import json
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_session(rows, baseline="normal"):
    require(rows and rows[0].get("event") == "starting" and rows[0].get("time_unit") == "us",
            "Missing microsecond session header")
    end = rows[-1]
    require(end.get("event") == "stopped" and end.get("errors") == []
            and all(end.get(k) == 0 for k in ("code", "events_lost", "realtime_buffers_lost", "short")),
            "Unfinished, malformed or lossy trace")
    lifecycle = [r["event"] for r in rows if r["event"] in {"bound", "ready", "error", "stopped", "starting"}]
    require(lifecycle in (["starting", "ready", "bound", "stopped"],
                          ["starting", "bound", "ready", "stopped"]), "Ambiguous capture lifecycle")
    events = [r for r in rows if r["event"] not in {"starting", "ready", "health", "stopped"}]
    require(events[0]["event"] == "bound" and events[0]["stage"] == baseline, "Missing expected baseline")
    times = [r["time"] for r in events]
    require(all(type(t) is int and t >= 0 for t in times) and times == sorted(times),
            "Invalid event timestamps")
    return events[1:]


def cycles(events):
    connected = True
    sequence = []
    current = None
    for row in events:
        event = row["event"]
        stamp = row["time"]
        if event == "port":
            if not row["changed"]:
                require(row["connected"] == connected, "Missing connection change")
                continue
            require(row["connected"] != connected, "Repeated connection state")
            connected = row["connected"]
            if not connected:
                require(current is None, "Incomplete enumeration")
                current = {"detached_us": stamp}
            else:
                require(current is not None, "Missing disconnect")
                current["connected_us"] = stamp
            continue
        require(connected and current is not None, "Event outside a connection")
        delay = stamp - current["connected_us"]
        if event == "enumerating":
            require("enumeration_start_us" not in current, "Unexpected enumeration retry")
            current["enumeration_start_us"] = delay
        elif event == "enumerated":
            require(row["success"] and "enumeration_start_us" in current
                    and "enumeration_end_us" not in current, "Unverified enumeration")
            current["enumeration_end_us"] = delay
        elif event == "profile":
            require("enumeration_end_us" in current, "Profile without enumeration")
            sequence.append(dict(current, profile_us=delay, stage=row["stage"]))
            current = None
        else:
            raise ValueError(f"Unexpected calibration event {event}")
    require(sequence and current is None, "Incomplete calibration")
    return sequence


def calibration(rows, hub):
    series = cycles(validate_session(rows))
    require(hub and hub[-1]["event"] == "stopped" and hub[-1].get("verification_errors") == 0,
            "Missing clean hub stop")
    stages = ["normal"] + [cycle["stage"] for cycle in series]
    require(stages[-1] == "normal", "Missing final normal mode")
    expected = []
    for index, stage in enumerate(stages):
        if index:
            expected.append(("transition", "unavailable", None))
        size = {"normal": 215, "update": 27}.get(stage)
        require(size is not None, "Unknown KeyLab mode")
        expected.extend([("transition", stage, None), ("verified", stage, size)])
    require([(r["event"], r["stage"], r.get("configuration_bytes")) for r in hub[:-1]] == expected,
            "Hub mode sequence differs from USBHUB3")
    return dict(verified_stages=stages, cycles=series, application_entered=None,
                short_pulses_calibrated=False, physical_marker_verified=False)


def report(edges_path, hub_path):
    edges, hub = edges_path.read_bytes(), hub_path.read_bytes()
    result = calibration([json.loads(line) for line in edges.splitlines()],
                         [json.loads(line) for line in hub.splitlines()])
    return dict(result, edges_sha256=sha256(edges).hexdigest(), hub_sha256=sha256(hub).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("edges", type=Path)
    parser.add_argument("hub", type=Path)
    args = parser.parse_args()
    print(json.dumps(report(args.edges, args.hub), indent=2))

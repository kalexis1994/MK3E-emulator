"""Compare the two standalone driver reads with an address-filtered USBPcap log."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .keylab_status import decode_reply
else:
    from keylab_status import decode_reply


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def verify(first, second, events):
    require(all(sample["stage"] == "update" and sample["profile_stable"] is True
                for sample in (first, second)), "Unstable device profile")
    require([row["event"] for row in first["replies"]] == ["GETSTATE"]
            and [row["event"] for row in second["replies"]] == ["GETSTATE", "GETSTATUS", "GETSTATE"],
            "Incomplete API sequence")
    api = first["replies"] + second["replies"]
    require([row["event"] for row in events] ==
            ["starting", "listening", "calibrated", "GETSTATE", "GETSTATE", "GETSTATUS", "GETSTATE", "stopped"]
            and events[0]["calibration_only"] is False and events[-1]["replies"] == 4
            and events[-1]["frames"] == 8, "Unexpected USB traffic or incomplete session")
    previous = 0
    for call, wire in zip(api, events[3:-1], strict=True):
        decoded = decode_reply(wire["event"], bytes.fromhex(wire["reply_hex"]))
        expected = dict(event=wire["event"], reply_hex=wire["reply_hex"], **decoded)
        require(call == expected and all(wire[k] == v for k, v in expected.items()),
                "API and bus response disagree")
        require(wire["time_us"] - wire["duration_us"] >= previous and wire["duration_us"] > 0,
                "Overlapping or empty USB interval")
        previous = wire["time_us"]
        require(decoded["state"] == 2 and decoded.get("status", 0) == decoded.get("poll_ms", 0) == 0,
                "Expected stable idle session")
    return dict(first=first, second=second, events=events, application_entered=None)


def replay(folder):
    trace = (folder / "events.jsonl").read_bytes()
    result = verify(json.loads((folder / "state.json").read_bytes()),
                    json.loads((folder / "idle.json").read_bytes()),
                    [json.loads(line) for line in trace.splitlines()])
    return dict(result, trace_sha256=sha256(trace).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    print(json.dumps(replay(parser.parse_args().folder), indent=2))

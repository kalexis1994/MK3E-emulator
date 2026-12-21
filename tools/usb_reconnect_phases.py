"""Compare hub reset-change timing across manual boots, RF tests and stock recoveries."""
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .dfu_timing import fixture
    from .port_edge_report import cycles, require, validate_session
else:
    from dfu_timing import fixture
    from port_edge_report import cycles, require, validate_session

OUT = Path(__file__).resolve().parents[1] / "out"


def sources():
    trial = fixture("entry-delay-trial")
    yield fixture("usb-port-calibration")["edges_sha256"], "normal", ["manual"] * 3
    yield fixture("dfu-tail")["calibration"]["edges_sha256"], "update", ["manual"] * 2
    yield fixture("dfu-boot-reads")["edges_sha256"], "update", ["manual"]
    yield fixture("dfu-early-status")["edges_sha256"], "normal", ["manual"]
    yield fixture("port-pulse-trial")["port"]["edges_sha256"], "normal", ["manual", "RF07", "stock07"]
    yield trial["diagnostic"]["hashes"][0], "update", ["RF08"]
    yield trial["recovery"]["hashes"][0], "update", ["stock08"]


def phases(rows, baseline, labels):
    events = validate_session(rows, baseline)
    boots = cycles(events)
    require(len(labels) == len(boots), "Unmatched reconnects")
    changes = [r["time"] for r in events if r.get("reset_changed")]
    result = []
    for label, boot in zip(labels, boots):
        t = boot["connected_us"]
        offsets = [stamp-t for stamp in changes if boot["detached_us"] <= stamp <= t+boot["profile_us"]]
        result.append(dict(label=label, profile=boot["stage"], disconnected_us=t-boot["detached_us"],
                           enumeration_start_us=boot["enumeration_start_us"], reset_changes_us=offsets,
                           enumeration_end_us=boot["enumeration_end_us"], profile_us=boot["profile_us"]))
    require(sum(len(r["reset_changes_us"]) for r in result) == len(changes), "Unassigned reset change")
    return result


def compare(sessions):
    require([(s["sha256"], s["baseline"], [r["label"] for r in s["boots"]]) for s in sessions]
            == list(sources()), "Mismatched source history")
    boots = [r for s in sessions for r in s["boots"]]
    for boot in boots:
        changes = boot["reset_changes_us"]
        require(len(changes) == 2 and 0 < boot["enumeration_start_us"] < changes[0] < changes[1]
                < boot["enumeration_end_us"] <= boot["profile_us"], "Reset pattern differs")
    runs = {r["label"]: r for r in boots if r["label"] != "manual"}
    deltas = []
    for test in ("07", "08"):
        attempt, stock = runs["RF"+test], runs["stock"+test]
        require(attempt["profile"] == "update" and stock["profile"] == "normal", "Unexpected profile")
        deltas.append(stock["disconnected_us"] - attempt["disconnected_us"])
    ranges = []
    for index in range(2):
        values = [r["reset_changes_us"][index] for r in boots]
        ranges.append([min(values), max(values)])
    return dict(manual_boots=len(boots)-len(runs), transfer_boots=len(runs),
                reset_change_ranges_us=ranges, stock_minus_rf_disconnected_us=deltas,
                processor_reset=None, application_entered=None)


def replay():
    paths = {sha256(path.read_bytes()).hexdigest(): path for path in OUT.glob("edges-*/events.jsonl")}
    sessions = []
    for digest, baseline, labels in sources():
        data = paths[digest].read_bytes()
        require(sha256(data).hexdigest() == digest, "Changed port trace")
        boots = phases([json.loads(line) for line in data.splitlines()], baseline, labels)
        sessions.append(dict(sha256=digest, baseline=baseline, boots=boots))
    return dict(sessions=sessions, comparison=compare(sessions))


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))

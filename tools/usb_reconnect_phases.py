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
    repeat = fixture("entry-delay-activity")
    yield repeat["diagnostic"]["transfer"]["hashes"][0], "update", ["RF08_repeat"]
    yield repeat["recovery"]["transfer"]["hashes"][0], "update", ["stock08_repeat"]
    yield fixture("official-update-timeline")["usb"]["transfer"]["hashes"][0], "update", ["stock_reference"]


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


def synchronized_transfers(runs):
    first = fixture("entry-delay-trial")
    repeat = fixture("entry-delay-activity")
    stock = fixture("official-update-timeline")["usb"]["transfer"]
    records = {
        "RF08": first["diagnostic"], "stock08": first["recovery"],
        "RF08_repeat": repeat["diagnostic"]["transfer"],
        "stock08_repeat": repeat["recovery"]["transfer"], "stock_reference": stock,
    }
    groups = {"update": [], "normal": []}
    for label, record in records.items():
        boot = runs[label]
        timing = record["timing"]
        expected = "update" if label.startswith("RF") else "normal"
        require(record["terminal_reply"] == "000100000700" and expected == timing["stage"] == boot["profile"],
                "Unexpected terminal status or profile")
        require(boot["disconnected_us"] == timing["detached_us"]
                and boot["profile_us"] == timing["connect_to_profile_us"]
                and record["manifest_to_profile_us"] == timing["manifest_to_disconnect_us"]
                + timing["detached_us"] + timing["connect_to_profile_us"], "Inconsistent hub timeline")
        groups[expected].append(timing)

    def ranges(key):
        return {stage: [min(values), max(values)] for stage, rows in groups.items()
                if (values := [row[key] for row in rows])}

    before = ranges("manifest_to_disconnect_us")
    detached = ranges("detached_us")
    return dict(state_7_to_disconnect_us=before, detached_us=detached,
                shortest_normal_minus_longest_update_us=detached["normal"][0] - detached["update"][1],
                timing_alone_identifies_request=False, cause_of_difference=None)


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
    for test in ("07", "08", "08_repeat"):
        attempt, stock = runs["RF"+test], runs["stock"+test]
        require(attempt["profile"] == "update" and stock["profile"] == "normal", "Unexpected profile")
        deltas.append(stock["disconnected_us"] - attempt["disconnected_us"])
    ranges = []
    for index in range(2):
        values = [r["reset_changes_us"][index] for r in boots]
        ranges.append([min(values), max(values)])
    return dict(manual_boots=len(boots)-len(runs), transfer_boots=len(runs),
                reset_change_ranges_us=ranges, stock_minus_rf_disconnected_us=deltas,
                synchronized=synchronized_transfers(runs), processor_reset=None, application_entered=None)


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

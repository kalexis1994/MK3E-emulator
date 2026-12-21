"""Align a manual Update restart and fixed idle reads on the shared observer clock."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import paired_usb_report as paired
    from .keylab_status import decode_reply
    from .port_edge_report import require
else:
    import paired_usb_report as paired
    from keylab_status import decode_reply
    from port_edge_report import require


def analyze(metadata, edges, usb):
    baseline = metadata.get("baseline", "update")
    require(baseline in ("normal", "update"), "Unexpected baseline")
    cycles = paired.checked_cycles(metadata, edges, baseline)
    require(len(cycles) == 1 and cycles[0]["stage"] == "update", "Expected one manual Update restart")
    cycle = cycles[0]
    profile = cycle["connected_us"] + cycle["profile_us"]
    require([r["event"] for r in usb[:2]] == ["starting", "listening"]
            and usb[0]["calibration_only"] is False and usb[-1]["event"] == "stopped",
            "Incomplete observer lifecycle")
    traffic = [r for r in usb[2:-1] if r["event"] != "calibrated"]
    require(len(traffic) == usb[-1]["replies"] and usb[-1]["frames"] >= 2*len(traffic),
            "Incomplete reply count")
    previous = profile
    samples, language = [], []
    for row in traffic:
        end = row["time_us"]
        start = end - row["duration_us"]
        require(previous <= start < end, "Overlapping traffic or reply outside the new profile")
        previous = end
        if row["event"] == "language":
            language.append(end-profile)
            continue
        fields = decode_reply(row["event"], bytes.fromhex(row["reply_hex"]))
        require(all(row[k] == v for k, v in fields.items()), "USB decoding mismatch")
        samples.append(dict(event=row["event"], reply_hex=row["reply_hex"],
                            start_us=start-profile, end_us=end-profile, **fields))
    require(samples and samples[0]["event"] == "GETSTATE", "First state missing")
    return dict(**metadata, connect_to_profile_us=cycle["profile_us"],
                language_after_profile_us=language, replies_after_profile=samples,
                first_reply_after_connect_us=cycle["profile_us"]+samples[0]["end_us"],
                application_entered=None)


def compare(report, driver):
    require(driver["restart"] and driver["profile"] == "update", "Missing driver restart record")
    offsets = [0, 50, 250, 1000, 3000]
    early_status = report.get("baseline") == "normal"
    groups = driver["samples"]
    require(groups and [s["target_ms"] for s in groups] == offsets[:len(groups)],
            "Unexpected sample schedule")
    for index, sample in enumerate(groups):
        replies = sample["replies"]
        require(replies and replies[0]["event"] == "GETSTATE", "Expected a state read")
        if replies[0]["state"] != 2:
            require(len(replies) == 1 and index == len(groups)-1, "Reads after nonidle state")
        elif not early_status and index < len(offsets)-1:
            require(len(replies) == 1 and index+1 < len(groups), "Incomplete idle baseline")
        else:
            require(len(replies) >= 2 and replies[1]["event"] == "GETSTATUS", "Missing status")
            status = replies[1]
            idle = status["reply_hex"] == "000000000200"
            expected = ["GETSTATE", "GETSTATUS"] + (["GETSTATE"] if idle else [])
            require([r["event"] for r in replies] == expected, "Unexpected status follow-up")
            continued = idle and replies[-1]["state"] == 2 and index < len(offsets)-1
            require(continued == (index+1 < len(groups)), "Incomplete schedule or reads after change")
    api = [reply for sample in groups for reply in sample["replies"]]
    observed = report["replies_after_profile"]
    require(len(observed) == len(api), "Driver and capture counts differ")
    for wire, row in zip(observed, api):
        require({k: v for k, v in wire.items() if k not in ("start_us", "end_us")} == row,
                "Driver and capture disagree")
    return dict(report, driver=driver, all_states_idle=all(row["state"] == 2 for row in api))


def replay(folder):
    report = paired.replay(folder, analyze=analyze)
    result = compare(report, json.loads((folder / "readback.json").read_bytes()))
    baseline = folder / "steady.json"
    if baseline.is_file():
        prior = json.loads(baseline.read_bytes())
        require(prior["restart"] is False and prior["profile"] == "update", "Bad steady baseline")
        result.update(steady=prior, matches_steady=prior["samples"] == result["driver"]["samples"])
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    print(json.dumps(replay(parser.parse_args().folder), indent=2))

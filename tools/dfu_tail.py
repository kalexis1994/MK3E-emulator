"""Recover language-list reply timing omitted by the original DFU status summaries."""
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from . import dfu_timing, keylab_status_report, paired_usb_report
    from .port_edge_report import require
else:
    import dfu_timing, keylab_status_report, paired_usb_report
    from port_edge_report import require

ROOT = Path(__file__).resolve().parents[1]


def tail(rows):
    summary = keylab_status_report.summarize(rows)
    final = summary["last_getstatus"]
    require(final["reply_hex"] == "000100000700", "Unexpected manifestation status")
    index = rows.index(final)
    later = rows[index + 1:-1]
    require(all(set(r) == {"event", "time_us"} and r["event"] == "calibrated" for r in later),
            "Expected only timestamped language replies after manifestation")
    offsets = [r["time_us"] - final["time_us"] for r in later]
    require(offsets and offsets[0] > 0 and offsets == sorted(set(offsets)), "Missing or unordered replies")
    return offsets


def sessions():
    stock = dfu_timing.fixture("stock-capture-second-pc")
    yield "stock-2", stock["final_usb_mode"], stock["status"]["trace_sha256"]
    for name in ("gpio-display", "usb-entry", "port-pulse"):
        trial = dfu_timing.fixture(name + "-trial")
        version = trial["package"]["version"]
        if name == "port-pulse":
            _, _, attempted, restored = trial["port"]["verified_stages"]
        else:
            attempted, restored = trial["diagnostic_mode_after_transfer"], trial["mode_after_recovery"]
        yield version, attempted, trial["diagnostic"]["trace_sha256"]
        yield version + "-recovery", restored, trial["recovery"]["trace_sha256"]


def history():
    sources = {sha256(path.read_bytes()).hexdigest(): path
               for path in (ROOT / "out").glob("status-*/events.jsonl")}
    result = []
    for label, mode, digest in sessions():
        data = sources[digest].read_bytes()
        require(sha256(data).hexdigest() == digest, "Trace changed")
        times = tail([json.loads(line) for line in data.splitlines()])
        result.append(dict(label=label, verified_mode=mode, after_manifest_us=times,
                           trace_sha256=digest))
    return result


def gaps(times):
    return [right-left for left, right in zip(times, times[1:])]


def compare(boots, transfers):
    reference = {row["stage"]: row["language_after_profile_us"] for row in boots}
    require(set(reference) == {"normal", "update"} and len(boots) == 2, "Missing calibration")
    require([(r["label"], r["verified_mode"], r["trace_sha256"]) for r in transfers] == list(sessions()),
            "Missing or mismatched status source")
    deviations = []
    for row in transfers:
        expected = reference[row["verified_mode"]]
        actual = row["after_manifest_us"]
        require(len(expected) == len(actual) > 0, "Language reply counts differ")
        require(actual[0] > 0 and expected[0] > 0 and all(t > 0 for t in gaps(actual) + gaps(expected)),
                "Invalid language timing")
        deviations.extend(abs(a-b) for a, b in zip(gaps(actual), gaps(expected)))
    trial = dfu_timing.fixture("port-pulse-trial")
    _, attempt, restored = trial["port"]["cycles"]
    timings = []
    for row, cycle in zip(transfers[-2:], (attempt, restored)):
        stage = cycle["stage"]
        require(stage == row["verified_mode"], "Unexpected RF 07 profile")
        to_language = row["after_manifest_us"][0]
        detached = cycle["connected_us"] - cycle["detached_us"]
        remainder = to_language - detached - cycle["profile_us"]
        # Subtract durations only. Historical ETW and USBPcap origins were independent.
        assumed = reference[stage][0]
        require(remainder >= assumed, "Impossible phase order")
        timings.append(dict(label=row["label"], manifest_to_language_us=to_language,
                            disconnect_to_profile_us=detached + cycle["profile_us"],
                            remaining_us=remainder, assumed_profile_to_language_us=assumed,
                            estimated_manifest_to_disconnect_us=remainder-assumed))
    return dict(max_language_gap_difference_us=max(deviations, default=None), rf07=timings,
                historical_clocks_synchronized=False, application_entered=None)


def replay(folder):
    calibration = paired_usb_report.replay(folder)
    transfers = history()
    return dict(calibration=calibration, transfers=transfers, analysis=compare(calibration["boots"], transfers))


if __name__ == "__main__":
    print(json.dumps(replay(ROOT / "out/paired-2b3c0ee19c54"), indent=2))

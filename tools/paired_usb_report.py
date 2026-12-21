"""Validate a passive two-boot calibration and align the two relative timelines."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .keylab_status_report import summarize
    from .port_edge_report import cycles, require, validate_session
else:
    from keylab_status_report import summarize
    from port_edge_report import cycles, require, validate_session


def checked_events(metadata, edges, baseline="update"):
    require(metadata.get("baseline", "update") == baseline, "Unexpected initial profile")
    require(metadata["clock"] == "system-relative-us" and metadata["errors"] == []
            and 0 <= metadata["max_skew_us"] <= 5000, "Clock check failed")
    return validate_session(edges, baseline=baseline)


def checked_cycles(metadata, edges, baseline="update"):
    return cycles(checked_events(metadata, edges, baseline))


def calibration(metadata, edges, usb):
    series = checked_cycles(metadata, edges)
    require([c["stage"] for c in series] == ["update", "normal"], "Expected Update then normal")
    require([r["event"] for r in usb[:2]] == ["starting", "listening"]
            and usb[-1]["event"] == "stopped" and usb[0]["calibration_only"] is False,
            "Incomplete USB session")
    replies = usb[2:-1]
    require(len(replies) == usb[-1]["replies"] and usb[-1]["frames"] >= 2*len(replies)
            and all(r["event"] == "language" for r in replies), "Unexpected control traffic")
    previous = 0
    for row in replies:
        start = row["time_us"] - row["duration_us"]
        require(previous <= start < row["time_us"], "Unordered language replies")
        previous = row["time_us"]
    result = []
    used = 0
    for index, cycle in enumerate(series):
        profile = cycle["connected_us"] + cycle["profile_us"]
        stop = series[index+1]["detached_us"] if index+1 < len(series) else float("inf")
        times = [row["time_us"] - profile for row in replies
                 if profile <= row["time_us"] - row["duration_us"] and row["time_us"] < stop]
        require(times, "No language response following this profile")
        used += len(times)
        result.append(dict(stage=cycle["stage"], connect_to_profile_us=cycle["profile_us"],
                           language_after_profile_us=times))
    require(used == len(replies), "Unassigned response")
    return dict(**metadata, boots=result)


def manifestation(usb):
    """Validate one DFU sequence, keeping language reads separate from DFU replies."""
    languages = [r for r in usb if r["event"] == "language"]
    status = [dict(event="calibrated") if r["event"] == "language" else r for r in usb[:-1]]
    status.append(dict(usb[-1], replies=usb[-1]["replies"]-len(languages)))
    summary = summarize(status)
    final = summary["last_getstatus"]
    pairs = summary["leading_busy_idle_pairs"]
    require(summary["getstate"] == [2] and pairs > 0 and summary["getstatus_count"] == 2*pairs + 1
            and summary["status_codes"] == {"0": 2*pairs + 1}
            and final["reply_hex"] == "000100000700", "Unexpected DFU sequence")
    first = next(r for r in status if r["event"] == "GETSTATE")
    require(all(r["time_us"] <= first["time_us"]-first["duration_us"]
                or r["time_us"]-r["duration_us"] >= final["time_us"] for r in languages),
            "Language traffic during transfer")
    return summary, [r for r in languages if r["time_us"] > final["time_us"]]


def transfer(metadata, edges, usb):
    """Direct intervals require one transfer and one reconnect in the SAME paired run."""
    series = checked_cycles(metadata, edges)
    require(len(series) == 1, "Expected one reconnect")
    cycle = series[0]
    require(cycle["stage"] in {"update", "normal"}, "Unknown profile")
    summary, languages = manifestation(usb)
    require(languages, "Missing language reply")
    final = summary["last_getstatus"]
    detached, connected = cycle["detached_us"], cycle["connected_us"]
    profile = connected + cycle["profile_us"]
    require(final["time_us"] < detached < connected < profile, "Ambiguous order")
    previous = profile
    for row in languages:
        require(previous <= row["time_us"] - row["duration_us"] < row["time_us"],
                "Language traffic outside the new profile")
        previous = row["time_us"]
    return dict(stage=cycle["stage"], manifest_to_disconnect_us=detached-final["time_us"],
                detached_us=connected-detached, connect_to_profile_us=cycle["profile_us"],
                profile_to_language_us=languages[0]["time_us"]-profile, application_entered=None)


def replay(folder, *, analyze=calibration):
    tag = folder.name.removeprefix("paired-")
    metadata = json.loads((folder / "result.json").read_bytes())

    def read(source):
        raw = (folder.parent / (source + "-" + tag) / "events.jsonl").read_bytes()
        require(sha256(raw).hexdigest() == metadata[source + "_sha256"], "Mixed or modified session")
        return [json.loads(line) for line in raw.splitlines()]

    return analyze(metadata, read("edges"), read("status"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--transfer", action="store_true", help="Check one paired transfer instead of two boots")
    args = parser.parse_args()
    print(json.dumps(replay(args.folder, analyze=transfer if args.transfer else calibration), indent=2))

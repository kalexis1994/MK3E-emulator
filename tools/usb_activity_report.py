"""Locate USBPcap activity relative to a status reply and the paired port events."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import paired_usb_report as paired
    from .port_edge_report import require
    from .usb_activity_window import TRIGGERS, LIMIT_US, MAX_EVENTS, APP_MODE_LABEL
else:
    import paired_usb_report as paired
    from port_edge_report import require
    from usb_activity_window import TRIGGERS, LIMIT_US, MAX_EVENTS, APP_MODE_LABEL


def window(rows, trigger):
    record = rows[-1].get("activity")
    require(record and record["trigger"] == trigger and not record["overflow"]
            and record["limit_us"] == LIMIT_US, "Missing, incomplete or mismatched activity window")
    matches = [r for r in rows if r.get("event") == "GETSTATUS" and r["reply_hex"] == TRIGGERS[trigger]]
    require(matches and record["origin_us"] == matches[0]["time_us"], "Unverified activity origin")
    frames = record["frames"]
    require(len(frames) <= MAX_EVENTS and rows[-1]["event"] == "stopped", "Invalid window length")
    previous = 0
    for frame in frames:
        require(previous <= frame["offset_us"] <= LIMIT_US and type(frame["control_ep0"]) is bool
                and frame["phase"] in {"submit", "complete", "failed"}, "Invalid activity event")
        previous = frame["offset_us"]
    first = record.get("first_control")
    if first is not None:
        require(frames and frames[0] == dict(offset_us=first["submitted_us"], phase="submit", control_ep0=True),
                "Unmatched initial control request")
        if "completed_us" in first:
            require(first["phase"] in ("complete", "failed")
                    and dict(offset_us=first["completed_us"], phase=first["phase"], control_ep0=True) in frames[1:],
                    "Unmatched initial control completion")
    candidates = record.get("app_mode_candidates", [])
    for candidate in candidates:
        require(trigger == "manifest" and candidate["request"] == APP_MODE_LABEL
                and candidate["family"] == "class" and candidate["direction"] == "out",
                "Invalid mode candidate")
        start = candidate["submitted_us"]
        require(dict(offset_us=start, phase="submit", control_ep0=True) in frames,
                "Missing mode submission")
        if "completed_us" in candidate:
            end = candidate["completed_us"]
            require(start <= end and candidate["phase"] in ("complete", "failed")
                    and dict(offset_us=end, phase=candidate["phase"], control_ep0=True) in frames,
                    "Missing mode completion")
    if first and first["request"] == APP_MODE_LABEL:
        require(candidates and candidates[0] == first, "Inconsistent initial mode candidate")
    return record


def idle_calibration(metadata, edges, rows):
    events = paired.checked_events(metadata, edges)
    require(not events, "Unexpected port activity during calibration")
    require([r["event"] for r in rows[:2]] == ["starting", "listening"]
            and rows[0]["calibration_only"] is False, "Incomplete capture")
    reads = [r for r in rows[2:-1] if r["event"] not in ("calibrated", "language")]
    require([r["event"] for r in reads] == ["GETSTATE", "GETSTATUS", "GETSTATE"]
            and [r["reply_hex"] for r in reads] == ["02", TRIGGERS["idle"], "02"],
            "Expected one idle status sequence")
    require(rows[-1]["replies"] == 3 + sum(row["event"] == "language" for row in rows)
            and rows[-1]["frames"] >= 2 * rows[-1]["replies"], "Inconsistent calibration counts")
    record = window(rows, "idle")
    end = reads[-1]["time_us"] - record["origin_us"]
    start = end - reads[-1]["duration_us"]
    frames = record["frames"]
    require(0 <= start < end and frames[:2] == [
        dict(offset_us=start, phase="submit", control_ep0=True),
        dict(offset_us=end, phase="complete", control_ep0=True)], "Missing matching follow-up")
    return dict(**metadata, trigger="idle", follow_up_start_us=start, follow_up_end_us=end,
                activity=frames, application_entered=None)


def classify_frames(frames, timing, skew):
    detach = timing["manifest_to_disconnect_us"]
    connect = detach + timing["detached_us"]
    profile = connect + timing["connect_to_profile_us"]
    boundaries = (detach, connect, profile)
    groups = {key: [] for key in ("before_disconnect", "disconnected", "enumerating", "profiled", "boundary")}
    for frame in frames:
        t = frame["offset_us"]
        if any(abs(t-b) <= skew for b in boundaries):
            key = "boundary"
        elif t < detach:
            key = "before_disconnect"
        elif t < connect:
            key = "disconnected"
        else:
            key = "enumerating" if t < profile else "profiled"
        groups[key].append(frame)
    return groups


def transfer_activity(metadata, edges, rows):
    timing = paired.transfer(metadata, edges, rows)
    record = window(rows, "manifest")
    frames = record["frames"]
    _, languages = paired.manifestation(rows)
    end = languages[0]["time_us"] - record["origin_us"]
    start = end - languages[0]["duration_us"]
    require(dict(offset_us=start, phase="submit", control_ep0=True) in frames
            and dict(offset_us=end, phase="complete", control_ep0=True) in frames,
            "Missing first language exchange in the window")
    return dict(**metadata, timing=timing, first_control=record.get("first_control"),
                app_mode_candidates=record.get("app_mode_candidates"),
                activity=classify_frames(frames, timing, metadata["max_skew_us"]),
                application_entered=None, processor_reset=None)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--idle", action="store_true")
    args = parser.parse_args()
    print(json.dumps(paired.replay(args.folder, analyze=idle_calibration if args.idle else transfer_activity),
                     indent=2))

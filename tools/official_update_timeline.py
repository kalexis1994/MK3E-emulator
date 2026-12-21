"""Correlate the official 1.2.1 MCC session with passive DFU and hub observations offline."""
import argparse
import json
from hashlib import sha256
from pathlib import Path
import re

if __package__:
    from . import mcc_log_report as log, official_mode_transition as transition, paired_usb_report as paired
    from .port_edge_report import require
else:
    import mcc_log_report as log
    import official_mode_transition as transition
    import paired_usb_report as paired
    from port_edge_report import require

SAMPLE = re.compile(r"state: (In Progress|Entering App Mode) transferred: (\d+)/(\d+)")


def progress_samples(lines, *, expected_bytes=193412):
    samples = []
    for line in lines:
        match = log.LINE.fullmatch(line.rstrip())
        if not match or match[2] != "usb" or match[3] != "debug":
            continue
        event = SAMPLE.fullmatch(match[4])
        if event:
            samples.append((int(match[1]), event[1], int(event[2]), int(event[3])))
    require(samples and samples[0][2] == 0, "Missing initial progress")
    total = samples[-1][3]
    require(total == expected_bytes and all(0 <= sent <= size == total for _, _, sent, size in samples),
            "Unexpected image byte count")
    require(all(a[0] <= b[0] and a[2] <= b[2] and a[1] == "In Progress"
                for a, b in zip(samples, samples[1:])), "Unexpected sample order")
    require(samples[-1][1:] == ("Entering App Mode", total, total), "Missing final transition")
    return samples


def progress(lines, *, expected_bytes=193412):
    samples = progress_samples(lines, expected_bytes=expected_bytes)
    total = samples[-1][3]
    full = next(t for t, _, sent, _ in samples if sent == total)
    return dict(samples=len(samples), total_bytes=total, first_full_ms=full, entering_app_ms=samples[-1][0])


def mcc_observations(raw, *, expected_bytes=193412):
    lines = raw.decode("utf-8-sig", errors="replace").splitlines()
    report = log.summarize(lines)
    markers = report["markers"]
    require([m["kind"] for m in markers] == ["started", "burn_started", "poll_exit", "burn_completed", "closed"],
            "Expected one complete official MCC session")
    start, burn, exit_poll, completed, closed = [m["elapsed_ms"] for m in markers]
    samples = progress(lines, expected_bytes=expected_bytes)
    require(start < burn < samples["first_full_ms"] <= exit_poll < completed <= closed
            and markers[2]["mcc_state"] == 5 and exit_poll == samples["entering_app_ms"],
            "Inconsistent host progress")
    return dict(log_sha256=sha256(raw).hexdigest(), report=report, progress=samples,
                full_to_poll_exit_ms=exit_poll-samples["first_full_ms"],
                poll_exit_to_completion_ms=completed-exit_poll)


def nominal_alignment(host, created, manifest_us):
    # The logger origin precedes file creation. The first marker follows it.
    # This model excludes filesystem timestamp error and clock drift.
    start, _, poll, done, _ = host["report"]["markers"]
    earliest = created - (start["elapsed_ms"]+1)*1000
    require(0 < earliest <= created < manifest_us, "Unrelated MCC clock reference")

    def relative(event):
        ms = event["elapsed_ms"]
        return [earliest + ms*1000 - manifest_us, created + (ms+1)*1000 - manifest_us]

    return dict(poll_exit_after_manifest_us=relative(poll), burn_complete_after_manifest_us=relative(done),
                clock_error_bound_us=None)


def replay(folder, log_path):
    host = mcc_observations(log_path.read_bytes())
    clock = json.loads((folder / "clock.json").read_bytes())
    created = log_path.stat().st_birthtime_ns // 1000 - clock["origin_unix_us"]
    if (folder / "mcc-anchor.json").is_file():
        anchor = json.loads((folder / "mcc-anchor.json").read_bytes())
        require(anchor["process_start_us"] <= created and abs(created-anchor["log_created_us"]) <= 1,
                "Mismatched log creation time")

    def combine(metadata, edges, rows):
        usb = transition.summarize(metadata, edges, rows)
        manifest = rows[-1]["activity"]["origin_us"]
        alignment = nominal_alignment(host, created, manifest)
        require(alignment["poll_exit_after_manifest_us"][0] > 0
                and alignment["poll_exit_after_manifest_us"][1] < usb["first_control"]["completed_us"]
                and alignment["burn_complete_after_manifest_us"][0] > usb["transfer"]["manifest_to_profile_us"],
                "Check clock alignment and session pairing")
        return dict(usb=usb, mcc=host, nominal_alignment=alignment, firmware_contents_verified=False)

    return paired.replay(folder, analyze=combine)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    parser.add_argument("log", type=Path)
    args = parser.parse_args()
    print(json.dumps(replay(args.folder, args.log), indent=2))

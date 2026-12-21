"""Compare the two passive sessions without inferring a loader decision from timing."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import paired_usb_report as paired, usb_activity_report as activity
    from . import official_update_timeline as host
    from .port_edge_report import require
else:
    import paired_usb_report as paired
    import usb_activity_report as activity
    import official_update_timeline as host
    from port_edge_report import require


def summarize(metadata, edges, rows):
    status, _ = paired.manifestation(rows)
    events = activity.transfer_activity(metadata, edges, rows)
    first = events["first_control"]
    require(first and events["app_mode_candidates"] == [first]
            and first["phase"] == "complete", "No unique completed mode request")
    return dict(timing=events["timing"], dfu_replies=status["total_replies"],
                pairs=status["leading_busy_idle_pairs"],
                final_status=status["last_getstatus"]["reply_hex"],
                mode_request=first, duration_us=first["completed_us"]-first["submitted_us"],
                clock_skew_us=metadata["max_skew_us"],
                hashes=[metadata["edges_sha256"], metadata["status_sha256"]])


def compare(trial, recovery):
    require(trial["hashes"][0] != recovery["hashes"][0]
            and trial["hashes"][1] != recovery["hashes"][1], "Reused session")
    require(recovery["timing"]["stage"] == "normal", "Recovery profile not confirmed")
    require(trial["pairs"] == recovery["pairs"] == 3023
            and trial["final_status"] == recovery["final_status"] == "000100000700",
            "Unexpected transfer sequence")
    return dict(trial=trial, recovery=recovery,
                detached_difference_us=recovery["timing"]["detached_us"]-trial["timing"]["detached_us"],
                mode_duration_difference_us=recovery["duration_us"]-trial["duration_us"],
                firmware_contents_verified=False, bootloader_rejection=None,
                processor_reset=None, application_entry=None)


def mcc_transfers(path):
    lines = path.read_text(encoding="utf-8-sig", errors="replace").splitlines()
    markers = host.log.summarize(lines)["markers"]
    burns = [event for event in markers if event["kind"] not in ("started", "closed")]
    require([event["kind"] for event in burns] == ["burn_started", "poll_exit", "burn_completed"] * 2,
            "Expected both transfers in the same MCC session")
    results = []
    for start, poll, done in (burns[:3], burns[3:]):
        section = [line for line in lines if (m := host.log.LINE.fullmatch(line.rstrip()))
                   and start["elapsed_ms"] <= int(m[1]) <= done["elapsed_ms"]]
        samples = host.progress(section)
        require(samples["entering_app_ms"] == poll["elapsed_ms"], "Progress mismatch")
        results.append(dict(**samples, poll_exit=poll["mcc_state"],
                            completion_after_poll_ms=done["elapsed_ms"]-poll["elapsed_ms"]))
    return dict(trial=results[0], recovery=results[1])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trial", type=Path)
    parser.add_argument("recovery", type=Path)
    parser.add_argument("--mcc-log", type=Path)
    args = parser.parse_args()
    report = compare(paired.replay(args.trial, analyze=summarize),
                     paired.replay(args.recovery, analyze=summarize))
    if args.mcc_log:
        report["mcc"] = mcc_transfers(args.mcc_log)
    print(json.dumps(report, indent=2))

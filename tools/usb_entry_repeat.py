"""Offline RF05 comparison for a single clean return to Update and stock recovery."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from . import boot_enumeration_report as enumeration, paired_usb_report as paired
    from . import usb_activity_report as activity
    from . import usb_boot_history as history
    from .dfu_timing import fixture
    from .port_edge_report import require
else:
    import boot_enumeration_report as enumeration
    import paired_usb_report as paired
    import usb_activity_report as activity
    import usb_boot_history as history
    from dfu_timing import fixture
    from port_edge_report import require

OUT = Path(__file__).resolve().parents[1] / "out"
HUB = OUT / "boot-20261221T161004028085Z/events.jsonl"
TRIAL = OUT / "paired-91ba925aea36"
RECOVERY = OUT / "paired-a36ecfdffaf4"


def compare_controls(window, timing):
    controls = window["control_metadata"]
    require(not controls["overflow"] and not controls["unmatched"] and controls["controls"],
            "Incomplete control window")
    request, *returned = controls["controls"]
    mode = window["first_control"]
    require(mode and window["app_mode_candidates"] == [mode] and mode.get("phase") == "complete"
            and request["request"] == mode["request"] == activity.APP_MODE_LABEL
            and request["usb_status"] == enumeration.SUCCESS
            and all(request[k] == mode[k] for k in ("submitted_us", "completed_us")),
            "Unverified mode request")
    profiled = sum(timing[k] for k in ("manifest_to_disconnect_us", "detached_us", "connect_to_profile_us"))
    require(returned and returned[0]["submitted_us"] >= max(profiled, mode["completed_us"]),
            "Unexpected control before profile recognition")
    summary = enumeration.summarize_controls(returned)
    reference = fixture("boot-enumeration")["control"]["profiles"][timing["stage"]]
    return dict(mode_duration_us=mode["completed_us"] - mode["submitted_us"],
                control_count=len(summary), matches_manual_metadata=summary == reference,
                failed_controls=[r for r in summary if r["usb_status"] != enumeration.SUCCESS])


def analyze(metadata, edges, rows):
    # The strict single-cycle parser rejects failure identities, retries and extra profiles.
    result = activity.transfer_activity(metadata, edges, rows)
    timing = result["timing"]
    status, _ = paired.manifestation(rows)
    window = activity.window(rows, "manifest")
    controls = compare_controls(window, timing)
    return dict(timing=timing, controls=controls, pairs=status["leading_busy_idle_pairs"],
                mode_request=window["first_control"], dfu_replies=status["total_replies"],
                final_status=status["last_getstatus"]["reply_hex"],
                reply_counts=status["reply_counts"], max_skew_us=metadata["max_skew_us"],
                hashes=[metadata["edges_sha256"], metadata["status_sha256"]])


def replay():
    trial = paired.replay(TRIAL, analyze=analyze)
    recovery = paired.replay(RECOVERY, analyze=analyze)
    original = fixture("usb-entry-trial")
    require(trial["timing"]["stage"] == "update" and recovery["timing"]["stage"] == "normal",
            "Unexpected RF05 profile sequence")
    for current, key in [(trial, "diagnostic"), (recovery, "recovery")]:
        require(current["pairs"] == original[key]["leading_busy_idle_pairs"]
                and current["reply_counts"] == original[key]["reply_counts"],
                "DFU replies differ from the first RF05 pair")
    raw = HUB.read_bytes()
    rows = [json.loads(line) for line in raw.splitlines()]
    stages = [r["stage"] for r in rows if r["event"] == "transition"]
    verified = [(r["stage"], r["configuration_bytes"]) for r in rows if r["event"] == "verified"]
    require(stages == ["normal", "unavailable", "update", "unavailable",
                       "update", "unavailable", "normal"]
            and verified == [("normal", 215), ("update", 27), ("update", 27), ("normal", 215)]
            and rows[-1]["event"] == "stopped" and rows[-1]["verification_errors"] == 0,
            "Unexpected or incomplete hub history")
    return dict(trial=trial, recovery=recovery, hub_sha256=sha256(raw).hexdigest(),
                hub_samples=rows[-1]["samples"], package_sha256=original["package"]["sha256"],
                verified_stages=[stage for stage, _ in verified], max_gap_ms=rows[-1]["max_gap_ms"],
                live_marker_observed=False, failed_identity_observed=False, application_entry=None,
                bootloader_rejection=None, processor_reset=None)


def windows_snapshot(hub_digest):
    windows = {"repeat": history.hub_window(HUB, hub_digest)}
    removals = history.compare(windows, history.read_removals(windows))["repeat"]
    return dict(removals=removals["removals"], shared_lab_removals=removals["shared_lab_removals"],
                osvc={name: history.cached_query(key) for name, key in history.revision_keys().items()})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows-history", action="store_true", help="Also read local PnP and OS cache history")
    report = replay()
    if parser.parse_args().windows_history:
        report["windows"] = windows_snapshot(report["hub_sha256"])
    print(json.dumps(report, indent=2))

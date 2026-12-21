"""Compare a passive official transfer with the Windows driver's predicted mode request."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import entry_delay_evidence as trial, paired_usb_report as paired, usb_activity_report as activity
    from .dfu_timing import fixture
    from .port_edge_report import require
else:
    import entry_delay_evidence as trial
    import paired_usb_report as paired
    import usb_activity_report as activity
    from dfu_timing import fixture
    from port_edge_report import require


def compare(transfer, first, candidates):
    driver = fixture("mcc-driver-dispatch")
    timing = transfer["timing"]
    require(timing["stage"] == "normal" and transfer["pairs"] == 3023
            and transfer["terminal_reply"] == "000100000700", "Expected official transfer profile")
    require(candidates is not None, "Missing mode classifier")
    require(len(candidates) == 1 and candidates[0] == first, "Expected exactly one leading mode request")
    require(first["request"] == driver["predicted_label"] and first["family"] == "class"
            and first["direction"] == "out", "Unexpected driver prediction")
    require(first.get("phase") == "complete" and "completed_us" in first, "No successful completion")
    start, end = first["submitted_us"], first["completed_us"]
    disconnect = timing["manifest_to_disconnect_us"]
    require(0 <= start < disconnect - transfer["max_skew_us"] and start < end
            and end < disconnect + timing["detached_us"], "Ambiguous transition timing")
    previous = driver["captures"]["recovery"]
    return dict(request_duration_us=end-start, submission_to_disconnect_us=disconnect-start,
                completion_minus_disconnect_us=end-disconnect,
                duration_minus_previous_recovery_us=end-start-previous["matched_request_duration_us"],
                shorter_than_default_timeout=end-start < driver["default_timeout_ms"]*1000,
                previous_request_identified=False, processor_reset=None, bootloader_rejected=None,
                custom_application_entered=None)


def summarize(metadata, edges, usb):
    transfer = trial.recovery(metadata, edges, usb)
    observed = activity.transfer_activity(metadata, edges, usb)
    require(observed["timing"] == transfer["timing"], "Inconsistent transfer timing")
    first = observed["first_control"]
    candidates = observed["app_mode_candidates"]
    comparison = compare(transfer, first, candidates)
    return dict(transfer=transfer, first_control=first, candidate_count=len(candidates), comparison=comparison)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    print(json.dumps(paired.replay(args.folder, analyze=summarize), indent=2))

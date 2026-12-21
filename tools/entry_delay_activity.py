"""Replay the second RF 08 attempt and recovery using only saved, filtered metadata."""
import json

if __package__:
    from . import entry_delay_evidence as trial, paired_usb_report as paired, usb_activity_report as activity
    from .port_edge_report import require
else:
    import entry_delay_evidence as trial
    import paired_usb_report as paired
    import usb_activity_report as activity
    from port_edge_report import require

ATTEMPT = trial.ROOT / "out/paired-9040da68a003"
RECOVERY = trial.ROOT / "out/paired-994112c74f2a"


def summarize(metadata, edges, rows, *, diagnostic):
    observed = activity.transfer_activity(metadata, edges, rows)
    transfer = (trial.classify if diagnostic else trial.recovery)(metadata, edges, rows)
    timing = transfer["timing"]
    require(timing == observed["timing"], "Inconsistent transfer timing")
    groups = observed["activity"]
    require(not groups["boundary"] and not groups["enumerating"]
            and len(groups["before_disconnect"]) == len(groups["disconnected"]) == 1,
            "Ambiguous transition activity")
    sent = groups["before_disconnect"][0]
    done = groups["disconnected"][0]
    require(sent["control_ep0"] and done["control_ep0"]
            and sent["phase"] == "submit" and done["phase"] == "complete", "Unexpected EP0 activity")
    start, end = sent["offset_us"], done["offset_us"]
    first = observed["first_control"]
    if first is not None:
        require(first.get("completed_us") == end and first["submitted_us"] == start,
                "Expected matched control request")
    disconnect = timing["manifest_to_disconnect_us"]
    profile = transfer["manifest_to_profile_us"]
    failures = [r["offset_us"]-profile for r in groups["profiled"] if r["phase"] == "failed"]
    return dict(transfer=transfer, first_control=first, submit_us=start, completion_us=end,
                submit_to_disconnect_us=disconnect-start, completion_minus_disconnect_us=end-disconnect,
                event_spacing_us=end-start, post_profile_frames=len(groups["profiled"]),
                failed_completions_after_profile_us=failures)


def compare(attempt, recovery):
    test, stock = attempt["transfer"], recovery["transfer"]
    require(test["timing"]["stage"] == "update" and stock["timing"]["stage"] == "normal"
            and test["pairs"] == 15 and stock["pairs"] == 3023 and test["hashes"] != stock["hashes"],
            "Expected separate RF 08 and recovery observations")
    for run in (attempt, recovery):
        disconnect = run["transfer"]["timing"]["manifest_to_disconnect_us"]
        require(run["submit_us"] + run["submit_to_disconnect_us"] == disconnect
                and run["completion_us"] - disconnect == run["completion_minus_disconnect_us"]
                and run["event_spacing_us"] == run["completion_us"] - run["submit_us"],
                "Timing mismatch")
    return dict(stock_minus_rf_submit_us=recovery["submit_us"]-attempt["submit_us"],
                stock_minus_rf_submit_to_disconnect_us=recovery["submit_to_disconnect_us"]
                - attempt["submit_to_disconnect_us"],
                stock_minus_rf_detached_us=stock["timing"]["detached_us"]-test["timing"]["detached_us"],
                same_control_request=None, application_entered=None, bootloader_rejected=None, processor_reset=None)


def replay():
    attempt = paired.replay(ATTEMPT, analyze=lambda *args: summarize(*args, diagnostic=True))
    recovery = paired.replay(RECOVERY, analyze=lambda *args: summarize(*args, diagnostic=False))
    return dict(diagnostic=attempt, recovery=recovery, comparison=compare(attempt, recovery))


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))

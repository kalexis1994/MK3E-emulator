"""Classify one RF 08 observation without assigning a bootloader decision."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import paired_usb_report as paired
    from .bank_display_trial import ENTRY_DELAY, require
    from .port_marker import candidate_windows
else:
    import paired_usb_report as paired
    from bank_display_trial import ENTRY_DELAY, require
    from port_marker import candidate_windows

MINIMUM_US = 2 * (1 << 26) // 64
EXPECTED_PAIRS = (ENTRY_DELAY.length + 64 + 63) // 64


def classify(metadata, edges, usb):
    events = paired.checked_events(metadata, edges)
    summary, languages = paired.manifestation(usb)
    require(summary["leading_busy_idle_pairs"] == EXPECTED_PAIRS, "Unexpected RF 08 transfer size")
    require(summary["longest_getstatus"]["ordinal"] == 1, "Unexpected RF 08 timing")
    final = summary["last_getstatus"]["time_us"]
    changes = [e for e in events if e["event"] == "port" and e["changed"]]
    require(all(e["time"] > final and e["connected"] is bool(i % 2)
                for i, e in enumerate(changes)), "Unexpected port transition")
    require(not any(e["event"] == "descriptor_error" for e in events), "Descriptor error")
    pulses = candidate_windows(events)
    result = dict(version="0.0.8", pairs=EXPECTED_PAIRS, terminal_reply=summary["last_getstatus"]["reply_hex"],
                  initial_states=summary["getstate"], first_status_us=summary["longest_getstatus"]["duration_us"],
                  dfu_replies=summary["total_replies"],
                  hashes=[metadata["edges_sha256"], metadata["status_sha256"]],
                  max_skew_us=metadata["max_skew_us"], conditional_minimum_us=MINIMUM_US,
                  changes_after_manifest_us=[e["time"]-final for e in changes],
                  pulse_candidates_us=[t-final for t in pulses],
                  language_after_manifest_us=[r["time_us"]-final for r in languages],
                  application_entered=None, bootloader_rejected=None, reset_detected=None)
    if len(changes) == 2:
        timing = paired.transfer(metadata, edges, usb)
        elapsed = timing["manifest_to_disconnect_us"] + timing["detached_us"] + timing["connect_to_profile_us"]
        initial = next(r for r in usb if r["event"] == "GETSTATE")
        from_initial = elapsed + final - initial["time_us"] + initial["duration_us"]
        result.update(timing=timing, manifest_to_profile_us=elapsed,
                      initial_state_request_to_profile_us=from_initial)
        # Even counting the whole observed DFU exchange gives the guest too little time.
        if timing["stage"] == "update" and from_initial + 50_000 < MINIMUM_US:
            return dict(result, observation="update_before_countdown_could_finish")
        return dict(result, observation="profile_returned_without_marker")
    if len(pulses) == 1 and pulses[0] - final >= MINIMUM_US and len(changes) in (11, 12):
        if len(changes) == 11 and not languages and not any(e["event"] == "profile" for e in events):
            return dict(result, observation="pulse_candidate_then_detached")
        if len(changes) == 12:
            # Analyze the final reconnect separately from the five pulses.
            last_edge = events.index(changes[-2])
            cycle, = paired.cycles(events[last_edge:])
            profile = cycle["connected_us"] + cycle["profile_us"]
            require(cycle["stage"] == "update" and languages
                    and all(r["time_us"] - r["duration_us"] >= profile for r in languages),
                    "Unexpected profile after pulses")
            return dict(result, observation="pulse_candidate_then_update")
    if len(changes) == 1 and not languages and all(e["event"] == "port" for e in events):
        return dict(result, observation="disconnect_only")
    return dict(result, observation="inconclusive")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    args = parser.parse_args()
    print(json.dumps(paired.replay(args.folder, analyze=classify), indent=2))

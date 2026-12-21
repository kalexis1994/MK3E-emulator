"""Replay the RF 05 trial, button-free power cycle and official recovery offline."""
import json
from hashlib import sha256

if __package__:
    from . import bank_display_trial as trial, usb_entry_marker as marker
    from .compare_stock_capture import REFERENCE, compare_replies, verified_modes
    from .keylab_status_report import report
else:
    import bank_display_trial as trial
    import usb_entry_marker as marker
    from compare_stock_capture import REFERENCE, compare_replies, verified_modes
    from keylab_status_report import report

OUT = trial.ROOT / "out"
HUB = OUT / "boot-20261221T005540613303Z/events.jsonl"
DIAGNOSTIC = OUT / "status-78e1cd347dfa/events.jsonl"
RECOVERY = OUT / "status-3303963fbcd0/events.jsonl"


def inspect():
    build = trial.USB_ENTRY
    package = trial.verify(build.path.read_bytes(), build)
    hub = HUB.read_bytes()
    rows = [json.loads(row) for row in hub.splitlines()]
    # Fixed historical session. Never assign an absent marker a negative execution verdict.
    modes = verified_modes(rows)
    trial.require(modes == ["normal", "update", "update", "update", "normal"],
                  "Different mode history")
    trial.require(not any(row.get("stage") == marker.STAGE for row in rows),
                  "Unexpected RF 05 candidate in archived session")
    diagnostic = report(DIAGNOSTIC)
    recovery = report(RECOVERY)
    return {
        "package": package,
        "hub_sha256": sha256(hub).hexdigest(),
        "hub_events": rows,
        "diagnostic": diagnostic,
        "recovery": recovery,
        "recovery_vs_stock": compare_replies(recovery, json.loads(REFERENCE.read_bytes())),
        "same_terminal_reply": diagnostic["last_getstatus"]["reply_hex"] == recovery["last_getstatus"]["reply_hex"],
        "diagnostic_mode_after_transfer": modes[2],
        "mode_after_button_free_restart": modes[3],
        "mode_after_recovery": modes[4],
        "live_marker_observed": False,
        "application_entered": None,
        "flash_contents_verified": False,
    }


if __name__ == "__main__":
    print(json.dumps(inspect(), indent=2))

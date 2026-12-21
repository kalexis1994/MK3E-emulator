"""Offline comparison of the RF 04 attempt and its separate official restoration."""
import json
from hashlib import sha256

if __package__:
    from . import bank_display_trial as trial
    from .compare_stock_capture import REFERENCE, compare_replies, verified_modes
    from .keylab_status_report import report
else:
    import bank_display_trial as trial
    from compare_stock_capture import REFERENCE, compare_replies, verified_modes
    from keylab_status_report import report

OUT = trial.ROOT / "out"
HUB = OUT / "boot-20261221T004328116718Z/events.jsonl"
DIAGNOSTIC = OUT / "status-ccb7841fdd05/events.jsonl"
RECOVERY = OUT / "status-928bb4ccc3f4/events.jsonl"


def inspect():
    build = trial.GPIO_DISPLAY
    package = trial.verify(build.path.read_bytes(), build)
    hub = HUB.read_bytes()
    modes = verified_modes([json.loads(row) for row in hub.splitlines()])
    trial.require(modes == ["normal", "update", "update", "normal"], "Different mode history")
    diagnostic = report(DIAGNOSTIC)
    recovery = report(RECOVERY)
    comparison = compare_replies(recovery, json.loads(REFERENCE.read_bytes()))
    # The traces are paired by the operator. Each has an independent time origin.
    return {
        "package": package,
        "hub_sha256": sha256(hub).hexdigest(),
        "verified_modes": modes,
        "diagnostic": diagnostic,
        "recovery": recovery,
        "recovery_vs_stock": comparison,
        "same_terminal_reply": diagnostic["last_getstatus"]["reply_hex"] == recovery["last_getstatus"]["reply_hex"],
        "diagnostic_mode_after_transfer": modes[2],
        "mode_after_recovery": modes[3],
        "application_entered": None,
        "flash_contents_verified": False,
    }


if __name__ == "__main__":
    print(json.dumps(inspect(), indent=2))

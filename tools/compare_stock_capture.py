"""Compare a USBPcap reply log and a separate same-port log offline."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .keylab_status_report import report
else:
    from keylab_status_report import report

FIXTURES = Path(__file__).resolve().parents[1] / "tests" / "fixtures"
REFERENCE = FIXTURES / "stock-status-1.2.1.json"


def verified_modes(rows):
    if not rows or rows[-1].get("event") != "stopped":
        raise ValueError("Unfinished hub session")
    modes = []
    pending = None
    for row in rows:
        if row["event"] == "transition":
            pending = row["stage"]
        elif row["event"] == "verified":
            stage = row["stage"]
            size = {"normal": 215, "update": 27}.get(stage)
            if stage != pending or size is None or row["configuration_bytes"] != size:
                raise ValueError("Unexpected or unpaired hub verification")
            modes.append(stage)
            pending = None
    if pending is not None or modes[:2] != ["normal", "update"] or len(modes) < 3:
        raise ValueError("Missing verified modes before or after the transfer")
    return modes


def compare_replies(actual, reference):
    fields = ("getstate", "total_replies", "getstatus_count", "leading_busy_idle_pairs",
              "status_codes", "states", "poll_ms", "reply_counts")
    differences = [name for name in fields if actual[name] != reference[name]]
    if actual["last_getstatus"]["reply_hex"] != reference["last_getstatus"]["reply_hex"]:
        differences.append("last_reply")
    return {
        "matching_stock_status_sequence": not differences,
        "differences": differences,
        "median_duration_delta_us": actual["median_duration_us"] - reference["median_duration_us"],
        "longest_duration_delta_us": (actual["longest_getstatus"]["duration_us"]
                                      - reference["longest_getstatus"]["duration_us"]),
    }


def compare(status_path, hub_path):
    status = report(status_path)
    hub = hub_path.read_bytes()
    modes = verified_modes([json.loads(line) for line in hub.splitlines()])
    reference = json.loads(REFERENCE.read_bytes())
    return {
        "reference_trace_sha256": reference["trace_sha256"],
        "status": status,
        "comparison": compare_replies(status, reference),
        "hub_trace_sha256": sha256(hub).hexdigest(),
        "verified_usb_modes": modes,
        "final_usb_mode": modes[-1],
        "loader_handoff_verified": False,
        "flash_contents_verified": False,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("status", type=Path)
    parser.add_argument("hub", type=Path)
    args = parser.parse_args()
    print(json.dumps(compare(args.status, args.hub), indent=2))

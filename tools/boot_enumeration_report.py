"""Compare manual enumeration with the observable portion of older post-DFU logs."""
import argparse
import json
from pathlib import Path

if __package__:
    from . import paired_usb_report as paired, usb_activity_report as activity
    from .dfu_timing import fixture
    from .port_edge_report import require
else:
    import paired_usb_report as paired
    import usb_activity_report as activity
    from dfu_timing import fixture
    from port_edge_report import require

SUCCESS = "0x00000000"
STALL = "0xc0000004"


def summarize_controls(controls):
    """Expose public transaction types and lengths only."""
    previous = 0
    for row in controls:
        require(previous <= row["submitted_us"] < row.get("completed_us", 0),
                "Incomplete or overlapping EP0 transactions")
        previous = row["completed_us"]
        require(row["request"] in {"device", "qualifier", "languages", "string",
                                   "configuration", "set_configuration"},
                "Unexpected request during manual enumeration")
        require(row["direction"] == ("out" if row["request"] == "set_configuration" else "in")
                and 0 <= row["returned"] <= row["requested"], "Invalid control length or direction")
    summary = [{k: r[k] for k in ("request", "requested", "returned", "usb_status")} for r in controls]
    require(len(summary) >= 3
            and summary[0] == dict(request="device", requested=18, returned=18, usb_status=SUCCESS)
            and summary[1] == dict(request="qualifier", requested=10, returned=0, usb_status=STALL)
            and summary[2] == dict(request="languages", requested=256, returned=4, usb_status=SUCCESS),
            "Missing device / qualifier stall / language sequence")
    require(sum(r["usb_status"] != SUCCESS for r in summary) == 1, "Additional control failure")
    return summary


def calibration(metadata, edges, rows):
    cycles = paired.checked_cycles(metadata, edges, baseline="normal")
    require([c["stage"] for c in cycles] == ["update", "normal"], "Missing manual boot pair")
    require([r["event"] for r in rows] == ["starting", "listening"] + ["language"] * 4 + ["stopped"],
            "Unexpected USB events during calibration")
    window = rows[-1]["activity"]
    require(window["trigger"] == "enumeration" and not window["overflow"] and not window["unmatched"],
            "Incomplete control metadata")
    controls = window["controls"]
    languages = [r["completed_us"] for r in controls if r["request"] == "languages"]
    require(languages == [r["time_us"] for r in rows[2:-1]]
            and rows[-1]["replies"] == len(languages)
            and rows[-1]["frames"] >= 2 * len(controls), "Inconsistent transaction totals")
    result = {}
    for i, cycle in enumerate(cycles):
        profile = cycle["connected_us"] + cycle["profile_us"]
        stop = cycles[i + 1]["detached_us"] if i + 1 < len(cycles) else float("inf")
        selected = [r for r in controls if profile <= r["submitted_us"] < stop]
        summary = summarize_controls(selected)
        require(selected[-1]["completed_us"] < stop, "Control spans two connections")
        result[cycle["stage"]] = summary
    require(sum(map(len, result.values())) == len(controls), "Unassigned control")
    return dict(**metadata, profiles=result)


def historical_sequence(metadata, edges, rows):
    """Only order, phases and language replies survived in the five older captures."""
    timing = paired.transfer(metadata, edges, rows)
    window = activity.window(rows, "manifest")
    frames = window["frames"]
    profile = sum(timing[k] for k in ("manifest_to_disconnect_us", "detached_us", "connect_to_profile_us"))
    require(len(frames) >= 4 and [r["phase"] for r in frames[:2]] == ["submit", "complete"]
            and all(r["control_ep0"] for r in frames[:2])
            and frames[1]["offset_us"] < profile - metadata["max_skew_us"]
            and frames[2]["offset_us"] >= profile - metadata["max_skew_us"],
            "Unaccounted activity before returning profile")
    ep0 = [r for r in frames[2:] if r["control_ep0"]]
    require(len(ep0) > 0 and len(ep0) % 2 == 0, "Incomplete control traffic")
    languages = [r["time_us"] - window["origin_us"] for r in rows
                 if r["event"] == "language" and r["time_us"] > window["origin_us"]]
    pairs = list(zip(ep0[::2], ep0[1::2], strict=True))
    require(all(a["phase"] == "submit" and b["phase"] in {"complete", "failed"} for a, b in pairs),
            "Overlapping or incomplete legacy observations")
    require([b["offset_us"] for _, b in pairs if b["offset_us"] in languages] == languages,
            "Incomplete language alignment")
    return dict(profile=timing["stage"], status_sha256=metadata["status_sha256"],
                completions=len(pairs),
                failed_positions=[i for i, (_, b) in enumerate(pairs, 1) if b["phase"] == "failed"],
                language_positions=[i for i, (_, b) in enumerate(pairs, 1) if b["offset_us"] in languages])


def historical_sources():
    activity_pair = fixture("entry-delay-activity")
    logo = fixture("logo-trial")
    return {
        "rf08_repeat": activity_pair["diagnostic"]["transfer"]["hashes"],
        "rf08_recovery": activity_pair["recovery"]["transfer"]["hashes"],
        "official": fixture("official-update-timeline")["usb"]["transfer"]["hashes"],
        "logo": logo["trial"]["hashes"],
        "logo_recovery": logo["recovery"]["hashes"],
    }


def compare(control, history):
    sources = historical_sources()
    require(set(history) == set(sources), "Incomplete historical coverage")
    for name, row in history.items():
        reference = control["profiles"][row["profile"]]
        require(row["status_sha256"] == sources[name][1], "Wrong source")
        require(row["completions"] == len(reference)
                and row["failed_positions"] == [i for i, r in enumerate(reference, 1)
                                                if r["usb_status"] != SUCCESS]
                and row["language_positions"] == [i for i, r in enumerate(reference, 1)
                                                  if r["request"] == "languages"],
                "Legacy sequence differs from control")
    return dict(matching_sequences=len(history), historical_failed_request_identity=None,
                application_entry=None, bootloader_rejected=None)


def replay(folder):
    control = paired.replay(folder, analyze=calibration)
    sources = {}
    for result in folder.parent.glob("paired-*/result.json"):
        metadata = json.loads(result.read_bytes())
        sources[metadata["edges_sha256"], metadata["status_sha256"]] = result.parent
    history = {name: paired.replay(sources[tuple(hashes)], analyze=historical_sequence)
               for name, hashes in historical_sources().items()}
    return dict(control=control, history=history, comparison=compare(control, history))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=Path)
    print(json.dumps(replay(parser.parse_args().folder), indent=2))

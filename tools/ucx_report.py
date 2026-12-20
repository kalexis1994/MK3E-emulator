"""Summarize the completed official 1.2.1 header capture offline."""
import argparse
from collections import Counter
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from statistics import median
from zipfile import ZipFile

if __package__:
    from . import stock_history as stock
else:
    import stock_history as stock


def check(ok, message):
    if not ok:
        raise ValueError(message)


def summarize(rows):
    """Require a complete, sequential capture. No per-request IDs were persisted."""
    check(rows and rows[0].get("time_unit") == "us", "Missing monitor header")
    end = rows[-1]
    check(end.get("event") == "stopped" and end.get("code") == 0 and
          end.get("events_lost") == end.get("realtime_buffers_lost") == end.get("short") == 0
          and end.get("errors") == [], "Incomplete trace or lost events")
    check(not any(row["event"] == "error" for row in rows), "Monitor error")
    links = [r for r in rows if r["event"] in ("attached", "detached")]
    check([r["event"] for r in links] == ["attached", "detached", "attached", "detached", "attached"],
          "Expected normal, update and restored connections")
    times = [r["time"] for r in links]
    check(times == sorted(set(times)), "Ambiguous connection timing")
    controls = [r for r in rows if r["event"] == "class"]
    check(controls and len(controls) % 2 == 0, "Missing interface transfers or unmatched event")
    check(times[2] < controls[0]["time"] <= controls[-1]["time"] < times[3],
          "Unexpected activity outside update connection")
    configs = [r for r in rows if r["event"] == "configuration" and r["stage"] == "complete"
               and r["usb_status"] == 0]
    check(any(times[2] < r["time"] < controls[0]["time"] and r["size"] == 27 for r in configs),
          "Missing update enumeration")
    normal = [r["time"] for r in configs if r["time"] > times[4] and r["size"] == 215]
    check(normal, "Missing normal enumeration")
    previous = times[2]
    outgoing = Counter()
    runs = []
    out_times = []
    longest_in = None
    failures = []
    for start, finish in zip(controls[::2], controls[1::2]):
        check(start["stage"] == "submit" and finish["stage"] == "complete"
              and previous <= start["time"] <= finish["time"]
              and all(start[k] == finish[k] for k in ("request", "direction", "requested")),
              "Cannot pair overlapping or mismatched control events")
        previous = finish["time"]
        check(0 <= finish["size"] <= start["requested"], "Inconsistent transfer size")
        if finish["usb_status"] != 0:
            failures.append(dict(status=f'0x{finish["usb_status"]:08X}', direction=finish["direction"],
                                 requested=finish["requested"], actual=finish["size"],
                                 last_control=finish is controls[-1],
                                 us_before_detach=times[3] - previous))
        elif finish["direction"] == "out" and finish["size"]:
            outgoing[finish["size"]] += 1
            if not runs or runs[-1]["bytes"] != finish["size"]:
                runs.append({"bytes": finish["size"], "count": 0})
            runs[-1]["count"] += 1
            out_times.append(previous)
        elif finish["direction"] == "in":
            duration = previous - start["time"]
            if longest_in is None or duration > longest_in["duration_us"]:
                longest_in = {"duration_us": duration, "prior_nonempty_out": len(out_times)}
    intervals = [b - a for a, b in zip(out_times, out_times[1:])]
    steady = intervals[1:]
    return {
        "interface_control_pairs": len(controls) // 2,
        "interface_interval_us": previous - controls[0]["time"],
        "successful_nonempty_out_sizes": {str(n): outgoing[n] for n in sorted(outgoing)},
        "successful_nonempty_out_bytes": sum(n * count for n, count in outgoing.items()),
        "out_runs": runs,
        "completion_timing": {
            "first_to_second_out_us": intervals[0] if intervals else None,
            "later_gap_count": len(steady),
            "later_min_us": min(steady) if steady else None,
            "later_median_us": median(steady) if steady else None,
            "later_max_us": max(steady) if steady else None,
            "longest_successful_in": longest_in,
        },
        "nonzero_usb_completions": failures,
        "disconnect_to_reconnect_us": times[4] - times[3],
        "last_control_to_normal_configuration_us": min(normal) - previous,
    }


def inspect(folder):
    raw = (folder / "headers.jsonl").read_bytes()
    result = summarize([json.loads(line) for line in raw.splitlines()])
    for mode, name in (("normal", "physical-usb"), ("update", "physical-update-usb"),
                       ("restored", "physical-usb")):
        sample = json.loads((folder / f"{mode}.json").read_bytes())
        fixture = json.loads((stock.OUT.parent / "tests/fixtures" / f"{name}.json").read_bytes())
        fields = ["device", "configuration"] + (["interface_label"] if mode == "update" else [])
        check(all(sample[key] == fixture[key] for key in fields), f"Wrong {mode} descriptors")

    filename, digest = stock.RELEASES["1.2.1"]
    archive = (stock.OUT / "stock-history" / filename).read_bytes()
    release = stock.inspect_release("1.2.1", archive)
    with ZipFile(BytesIO(archive)) as z:
        member = z.getinfo(release["member_61"]).file_size
    total = result["successful_nonempty_out_bytes"]
    result.update({
        "scope": "One official reinstallation. UCX interface control headers on the selected USB port.",
        "trace_sha256": sha256(raw).hexdigest(), "reference_zip_sha256": digest,
        "reference_zip_bytes": len(archive), "reference_member_bytes": member,
        "reference_application_bytes": release["application_bytes"],
        "out_length_matches_member": total == member,
        "out_length_minus_application": total - release["application_bytes"],
        "normal_update_restored_descriptors_verified": True,
        "payload_captured": False, "bootloader_erase_policy": "unknown",
        "custom_firmware_acceptance": "unknown", "flash_ready": False,
    })
    return result


def compare_catalog(report, catalog):
    """Compare only the aggregate metadata of the recorded stock session."""
    check(catalog["zip_sha256"] == report["reference_zip_sha256"], "Different ZIP reference")
    images = [i for i in catalog["entries"] if i.get("product") == 652]
    check(len(images) == 1, "Missing or ambiguous 61-key member")
    entry = images[0]
    prefix = entry["prefix_bytes_from_vectors"]
    check(entry["vector_table_candidates"] == 1 and entry["length_matches_vector_extent"]
          and entry["application"] - entry["data"] == prefix
          and entry["end_exclusive"] - entry["application"] == report["reference_application_bytes"]
          and entry["end_exclusive"] - entry["data"] == report["reference_member_bytes"],
          "Inconsistent Ghidra vector boundary")
    runs = report["out_runs"]
    check(runs and all(r["bytes"] > 0 and r["count"] > 0 for r in runs), "Invalid transfer runs")
    check(sum(r["bytes"] * r["count"] for r in runs) == report["successful_nonempty_out_bytes"],
          "Transfer runs do not match total")
    return {
        "vector_prefix_bytes": prefix,
        "first_out_size_matches_prefix": runs[0]["bytes"] == prefix,
        "remaining_out_size_matches_application":
            report["successful_nonempty_out_bytes"] - runs[0]["bytes"] == report["reference_application_bytes"],
        "content_identity_verified": False,
    }


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("folder", type=Path)
    cli.add_argument("--catalog", type=Path, help="Ghidra 1.2.1 catalog report")
    args = cli.parse_args()
    folder = args.folder
    report = inspect(folder)
    if args.catalog:
        report["ghidra"] = compare_catalog(report, json.loads(args.catalog.read_bytes()))
    output = folder / "report.json"
    output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(output)

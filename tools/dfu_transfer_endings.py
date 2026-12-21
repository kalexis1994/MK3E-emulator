"""Compare public DFU replies at the end of the nine recorded transfers offline."""
from hashlib import sha256
import json

if __package__:
    from . import dfu_tail, paired_usb_report
    from .dfu_timing import fixture
    from .port_edge_report import require
else:
    import dfu_tail, paired_usb_report
    from dfu_timing import fixture
    from port_edge_report import require


def sources():
    yield from dfu_tail.sessions()
    trial = fixture("entry-delay-trial")
    version = trial["package"]["version"]
    for key, label in (("diagnostic", version), ("recovery", version + "-recovery")):
        session = trial[key]
        yield label, session["timing"]["stage"], session["hashes"][1]


def ending(rows):
    summary, _ = paired_usb_report.manifestation(rows)
    status = [r for r in rows if r["event"] == "GETSTATUS"]
    pairs = summary["leading_busy_idle_pairs"]
    require(summary["reply_counts"] == {
        "000000000400": pairs, "000000000500": pairs, "000100000700": 1,
    }, "Unexpected status fields in transfer")
    busy, idle, manifest = status[-3:]
    return dict(pairs=pairs, last_replies=[r["reply_hex"] for r in status[-3:]],
                last_busy_us=busy["duration_us"], last_idle_us=idle["duration_us"],
                before_manifest_request_us=manifest["time_us"] - manifest["duration_us"] - idle["time_us"],
                manifest_reply_us=manifest["duration_us"])


def compare(records):
    require([(r["label"], r["profile"], r["sha256"]) for r in records] == list(sources()),
            "Missing or mismatched source")
    require({r["profile"] for r in records} == {"normal", "update"}, "Missing outcome")
    ranges = {}
    for profile in ("normal", "update"):
        times = [r["manifest_reply_us"] for r in records if r["profile"] == profile]
        ranges[profile] = [min(times), max(times)]
    return dict(getstatus_count=sum(2*r["pairs"] + 1 for r in records),
                distinct_endings=len({tuple(r["last_replies"]) for r in records}),
                manifest_reply_range_us=ranges,
                ranges_overlap=max(lo for lo, _ in ranges.values()) <= min(hi for _, hi in ranges.values()),
                validation_passed=None, application_entered=None)


def replay():
    logs = {sha256(path.read_bytes()).hexdigest(): path
            for path in (dfu_tail.ROOT / "out").glob("status-*/events.jsonl")}
    records = []
    for label, profile, digest in sources():
        raw = logs[digest].read_bytes()
        require(sha256(raw).hexdigest() == digest, "Changed trace")
        end = ending([json.loads(line) for line in raw.splitlines()])
        records.append(dict(label=label, profile=profile, sha256=digest, **end))
    return dict(transfers=records, comparison=compare(records))


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))

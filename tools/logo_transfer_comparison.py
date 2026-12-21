"""Compare the visible DFU replies around the logo trial using archived inputs only."""
from collections import Counter
from hashlib import sha256
from io import BytesIO
import json
from zipfile import ZipFile

if __package__:
    from . import paired_usb_report as paired
    from .dfu_timing import TRANSFER, fixture, units
    from .port_edge_report import require
    from .stock_history import OUT, RELEASES
else:
    import paired_usb_report as paired
    from dfu_timing import TRANSFER, fixture, units
    from port_edge_report import require
    from stock_history import OUT, RELEASES

STOCK_NAME, STOCK_DIGEST = RELEASES["1.2.1"]
STOCK = OUT / "stock-history" / STOCK_NAME
TRIAL = OUT / "logo-trial-61/RackForge-61-LOGO-TEST-1.2.1-experimental.kle3"
TRIAL_DIGEST = "f1acbafb68b04676435c04af6e49d46f6413d274bb413673eb7051ec287ec4c7"
MEMBER = "Kle3_fw_2__fw1_2_1_746__2025_08_27.bin"


def member(path, expected):
    raw = path.read_bytes()
    require(sha256(raw).hexdigest() == expected, "Wrong archived package")
    with ZipFile(BytesIO(raw)) as package:
        return package.read(MEMBER)


def compare_members(stock, trial):
    require(len(stock) == len(trial) == fixture("stock-ucx-1.2.1")["successful_nonempty_out_bytes"],
            "Member length differs from the UCX reference")
    changes = Counter(i // TRANSFER + 1 for i, (a, b) in enumerate(zip(stock, trial, strict=True))
                      if a != b)
    require(sum(changes.values()) == 99 and len(changes) == 3 and min(changes) > 1
            and max(changes) == min(changes) + 2, "Unexpected logo difference")
    return dict(member_bytes=len(stock), pairs=units(len(stock), TRANSFER),
                changed_blocks=[dict(ordinal=k, changed_bytes=v) for k, v in changes.items()])


def equal_length_sources(pairs):
    for record in fixture("dfu-transfer-endings")["transfers"]:
        if record["pairs"] == pairs:
            yield record["label"], record["profile"], record["sha256"]
    extra = {
        "rf08-repeat-recovery": fixture("entry-delay-activity")["recovery"]["transfer"],
        "official": fixture("official-update-timeline")["usb"]["transfer"],
        "logo-trial": fixture("logo-trial")["trial"],
        "logo-recovery": fixture("logo-trial")["recovery"],
        "rf05-repeat-recovery": fixture("usb-entry-repeat")["recovery"],
    }
    for name, record in extra.items():
        require(record["pairs"] == pairs, "Mismatched transfer length")
        yield name, record["timing"]["stage"], record["hashes"][1]


def compare_replies(rows, layout):
    summary, _ = paired.manifestation(rows)
    count = layout["pairs"]
    require(summary["leading_busy_idle_pairs"] == count, "Missing DFU pair")
    statuses = [r for r in rows if r["event"] == "GETSTATUS"]
    require([r["reply_hex"] for r in statuses] ==
            ["000000000400", "000000000500"] * count + ["000100000700"],
            "Unexpected status bytes or order")
    # Positions are one-based member chunks. Each recorded pair is busy, then idle.
    first = layout["changed_blocks"][0]["ordinal"]
    last = layout["changed_blocks"][-1]["ordinal"]
    require(1 < first <= last < count, "Missing surrounding blocks")
    before = statuses[2 * (first - 1) - 1]["time_us"]
    through = statuses[2 * last - 1]["time_us"]
    return dict(first_busy_duration_us=statuses[0]["duration_us"],
                first_busy_to_previous_idle_us=before - statuses[0]["time_us"],
                changed_span_us=through - before,
                last_changed_idle_to_manifest_us=statuses[-1]["time_us"] - through)


def replay():
    layout = compare_members(member(STOCK, STOCK_DIGEST), member(TRIAL, TRIAL_DIGEST))
    files = {sha256(p.read_bytes()).hexdigest(): p for p in OUT.glob("status-*/events.jsonl")}
    captures = {}
    seen = set()
    for name, profile, digest in equal_length_sources(layout["pairs"]):
        require(digest not in seen and name not in captures, "Reused capture")
        seen.add(digest)
        raw = files[digest].read_bytes()
        require(sha256(raw).hexdigest() == digest, "Changed status recording")
        timing = compare_replies([json.loads(line) for line in raw.splitlines()], layout)
        captures[name] = dict(profile=profile, status_sha256=digest, **timing)
    require(len(captures) == 10 and all(r["profile"] == ("update" if k == "logo-trial" else "normal")
                                        for k, r in captures.items()), "Missing or unexpected outcome")
    last = layout["changed_blocks"][-1]["ordinal"]
    return dict(layout=layout, captures=captures, matching_replies_per_transfer=2 * layout["pairs"] + 2,
                following_pairs=layout["pairs"] - last, member_order_observed=False,
                validation_result=None, application_entry=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))

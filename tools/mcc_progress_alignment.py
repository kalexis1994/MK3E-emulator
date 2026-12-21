"""Test two byte-counter models against archived MCC and USB observations only."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re

if __package__:
    from . import official_update_timeline as host, paired_usb_report as paired
    from . import logo_trial_report as logo, logo_transfer_comparison as comparison
    from .dfu_timing import fixture, TRANSFER, units
    from .port_edge_report import require
else:
    import official_update_timeline as host
    import paired_usb_report as paired
    import logo_trial_report as logo
    import logo_transfer_comparison as comparison
    from dfu_timing import fixture, TRANSFER, units
    from port_edge_report import require

INIT = re.compile(r"DFUUpdater Init with PID (\d+) in mode\s+DFU\.")
PAIRED_LOG = "f918768404aa7763c2569a5ac50e70ce3205478e59ec36d232261f782870f192"


def read_counter(lines):
    entries = [m for line in lines if (m := host.log.LINE.fullmatch(line.rstrip()))]
    targets = [(int(m[1]), int(init[1])) for m in entries
               if m[2] == "usb" and m[3] == "info" and (init := INIT.fullmatch(m[4]))]
    samples = host.progress_samples(lines)
    require(len(targets) == 1 and targets[0][1] == 652 and targets[0][0] <= samples[0][0],
            "Expected one KeyLab 61 DFU initialization before progress")
    require(all(sent == total or sent % TRANSFER == 0 for _, _, sent, total in samples),
            "Partial intermediate counter")
    return [(ms, sent) for ms, _, sent, _ in samples]


def check_counter_model(samples, completions, created_us, start_ms):
    """Intersect logger-origin intervals using integer microseconds relative to file creation."""
    earliest = -(start_ms + 1) * 1000
    lower, upper = earliest, 0
    misses = 0
    for ms, sent in samples:
        count = units(sent, TRANSFER)
        # A logged millisecond spans [ms*1000, ms*1000+999]. Exactly count
        # completions must precede the sample, including any at the sample time.
        stamp = created_us + ms * 1000
        left = completions[count - 1] - stamp - 999 if count else earliest
        right = completions[count] - stamp - 1 if count < len(completions) else 0
        misses += left > 0 or right < earliest
        lower, upper = max(lower, left), min(upper, right)
    # Expand each sample symmetrically, while keeping the origin in [earliest, 0].
    slack = max(0, lower, earliest - upper, (lower - upper + 1) // 2)
    return dict(individual_misses=misses, minimum_extra_us=slack)


def correlate(samples, start_ms, created_us, rows, observed, layout):
    comparison.compare_replies(rows, layout)
    statuses = [r["time_us"] for r in rows if r["event"] == "GETSTATUS"]
    require(len(statuses) == 2 * units(samples[-1][1], TRANSFER) + 1, "Wrong counter length")
    models = {name: check_counter_model(samples, statuses[index:-1:2], created_us, start_ms)
              for index, name in enumerate(("busy", "idle"))}
    first, last = (layout["changed_blocks"][i]["ordinal"] for i in (0, -1))
    nearby = [units(sent, TRANSFER) for _, sent in samples]
    before = max(i for i, n in enumerate(nearby) if n < first)
    after = next(i for i, n in enumerate(nearby) if n >= last)
    request = observed["mode_request"]
    nominal = created_us + samples[-1][0] * 1000 - statuses[-1]
    poll_window = [nominal - (start_ms + 1) * 1000, nominal + 999]
    require(request["submitted_us"] < poll_window[0] <= poll_window[1] < request["completed_us"],
            "Host transition outside the pending mode request")
    return dict(hashes=observed["hashes"], profile=observed["timing"]["stage"],
                pid=652, samples=len(samples), total_bytes=samples[-1][1],
                progress_bytes_near_logo=[sent for _, sent in samples[before:after+1]],
                models=models, entering_app_after_manifest_us=poll_window,
                pending_mode_request_us=[request["submitted_us"], request["completed_us"]])


def replay_session(folder, path, digest, index, reference):
    raw = path.read_bytes()
    require(sha256(raw).hexdigest() == digest, "Wrong MCC session")
    lines = raw.decode("utf-8-sig", errors="replace").splitlines()
    markers = host.log.summarize(lines)["markers"]
    require([m["kind"] for m in markers] == ["started"] +
            ["burn_started", "poll_exit", "burn_completed"] * (2 if digest == PAIRED_LOG else 1)
            + ["closed"], "Unexpected burn sequence")
    start, poll, done = markers[1+3*index:4+3*index]
    section = [line for line in lines if (m := host.log.LINE.fullmatch(line.rstrip()))
               and start["elapsed_ms"] <= int(m[1]) <= done["elapsed_ms"]]
    samples = read_counter(section)
    require(poll["mcc_state"] == 5 and poll["elapsed_ms"] == samples[-1][0], "Wrong poll exit")
    clock = json.loads((folder / "clock.json").read_bytes())
    created = path.stat().st_birthtime_ns // 1000 - clock["origin_unix_us"]

    def analyze(metadata, edges, rows):
        observed = logo.summarize(metadata, edges, rows)
        require(observed["hashes"] == reference["hashes"], "Unexpected USB session")
        layout = fixture("logo-transfer-comparison")["layout"]
        return correlate(samples, markers[0]["elapsed_ms"], created, rows, observed, layout)

    return dict(log_sha256=digest, **paired.replay(folder, analyze=analyze))


def replay():
    official = fixture("official-update-timeline")
    paired_runs = fixture("logo-trial")
    logs = {sha256(p.read_bytes()).hexdigest(): p for p in
            Path(os.environ["LOCALAPPDATA"], "KeyLab61Lab").glob("**/startup.log")}
    folders = {json.loads(p.read_bytes()).get("status_sha256"): p.parent
               for p in comparison.OUT.glob("paired-*/result.json")}
    sessions = {}
    for name, digest, index, reference in (
        ("official", official["mcc"]["log_sha256"], 0, official["usb"]["transfer"]),
        ("trial", PAIRED_LOG, 0, paired_runs["trial"]),
        ("recovery", PAIRED_LOG, 1, paired_runs["recovery"]),
    ):
        sessions[name] = replay_session(folders[reference["hashes"][1]], logs[digest],
                                        digest, index, reference)
    return dict(sessions=sessions, outbound_contents_verified=False, clock_error_bound_us=None,
                validation_result=None, application_entry=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))

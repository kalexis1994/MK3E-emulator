"""Compare saved KeyLab observations with two independent Windows history sources."""
from datetime import datetime, timezone
from hashlib import sha256
import json
from pathlib import Path
import struct
import subprocess

if __package__:
    from . import usb_entry_marker, paired_usb_report
    from .dfu_timing import FIXTURES, fixture
    from .port_edge_report import require
else:
    import usb_entry_marker
    import paired_usb_report
    from dfu_timing import FIXTURES, fixture
    from port_edge_report import require

OUT = FIXTURES.parents[1] / "out"


def revision_keys():
    profiles = {"normal": bytes(fixture("physical-usb")["device"]),
                "update": bytes(fixture("physical-update-usb")["device"]),
                "rf05": usb_entry_marker.DEVICE}
    return {name: "".join(f"{word:04X}" for word in struct.unpack_from("<HHH", data, 8))
            for name, data in profiles.items()}


def cached_query(key):
    """A revision-specific OS descriptor query is a machine-wide hint only."""
    import winreg
    path = "SYSTEM\\CurrentControlSet\\Control\\usbflags\\" + key
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, path) as entry:
            try:
                value, kind = winreg.QueryValueEx(entry, "osvc")
            except FileNotFoundError:
                return "no_osvc"
    except FileNotFoundError:
        return "no_key"
    require(kind == winreg.REG_BINARY and len(value) == 2, "Unexpected osvc schema")
    return "no_valid_response" if value == bytes(2) else "other_response"


def hub_sources():
    return {
        "rf03": fixture("entry-signal-trial")["trace_sha256"],
        "stock": fixture("stock-capture-second-pc")["hub_trace_sha256"],
        "rf04": fixture("gpio-display-trial")["hub_sha256"],
        "rf05": fixture("usb-entry-trial")["hub_sha256"],
        "manual": fixture("usb-port-calibration")["hub_sha256"],
        "rf07": fixture("port-pulse-trial")["port"]["hub_sha256"],
    }


def hub_window(path, digest):
    raw = path.read_bytes()
    require(sha256(raw).hexdigest() == digest, "Hub recording changed")
    rows = [json.loads(line) for line in raw.splitlines()]
    require(rows[-1]["event"] == "stopped" and rows[-1]["verification_errors"] == 0,
            "Incomplete hub recording")
    origin = datetime.strptime(path.parent.name, "boot-%Y%m%dT%H%M%S%fZ").replace(tzinfo=timezone.utc)
    removals = []
    current = None
    for row in rows[:-1]:
        if row["event"] == "verified":
            require(current is None and row["configuration_bytes"] ==
                    {"normal": 215, "update": 27}[row["stage"]], "Unverified source profile")
            current = row["stage"]
            if removals:
                removals[-1]["returning"] = current
        elif row["event"] == "transition" and row["stage"] == "unavailable":
            require(current is not None, "Unpaired disconnect")
            removals.append(dict(previous=current, offset_us=round(row["ms"] * 1000)))
            current = None
    require(current == "normal" and removals, "Incomplete hub session")
    return dict(start_us=round(origin.timestamp() * 1_000_000), duration_us=round(rows[-1]["ms"] * 1000),
                digest=digest, removals=removals)


def paired_window(folder):
    def analyze(metadata, edges, rows):
        timing = paired_usb_report.transfer(metadata, edges, rows)
        cycle, = paired_usb_report.checked_cycles(metadata, edges)
        origin = json.loads((folder / "clock.json").read_bytes())["origin_unix_us"]
        return dict(start_us=origin, duration_us=cycle["connected_us"] + cycle["profile_us"],
                    digest=metadata["edges_sha256"],
                    removals=[dict(previous="update", returning=timing["stage"],
                                   offset_us=cycle["detached_us"])])
    return paired_usb_report.replay(folder, analyze=analyze)


def recorded_windows():
    hubs = {sha256(p.read_bytes()).hexdigest(): p for p in OUT.glob("boot-*/events.jsonl")}
    windows = {name: hub_window(hubs[digest], digest) for name, digest in hub_sources().items()}
    folders = {json.loads(p.read_bytes())["edges_sha256"]: p.parent
               for p in OUT.glob("paired-*/result.json")}
    logo = fixture("logo-trial")
    sources = {"official": fixture("official-update-timeline")["usb"]["transfer"],
               "logo": logo["trial"], "logo_recovery": logo["recovery"]}
    for name, trace in sources.items():
        folder = folders[trace["hashes"][0]]
        metadata = json.loads((folder / "result.json").read_bytes())
        require(metadata["status_sha256"] == trace["hashes"][1], "Wrong USB session")
        windows[name] = paired_window(folder)
    ordered = sorted(windows.values(), key=lambda w: w["start_us"])
    require(all(a["start_us"] + a["duration_us"] < b["start_us"]
                for a, b in zip(ordered, ordered[1:])), "Overlapping observation windows")
    return windows


def read_removals(windows):
    selection = {name: {k: window[k] for k in ("start_us", "duration_us")}
                 for name, window in windows.items()}
    reader = Path(__file__).with_name("read_usb_removals.ps1")
    raw = subprocess.check_output(["pwsh", "-NoProfile", "-NonInteractive", "-File", str(reader)],
                                  input=json.dumps(selection), text=True)
    return json.loads(raw)


def compare(windows, observations):
    require(set(windows) == set(observations), "Missing removal window")
    result = {}
    for name, window in windows.items():
        rows = observations[name]
        expected = window["removals"]
        require(all(r["family"] in {"keylab", "shared_lab"} and r["device_count"] > 0
                    and 0 <= r["offset_us"] <= window["duration_us"] for r in rows),
                "Unexpected removal event")
        keylab = [r for r in rows if r["family"] == "keylab"]
        require(len(keylab) == len(expected), "Missing or additional KeyLab removal in " + name)
        aligned = []
        for actual, reference in zip(keylab, expected, strict=True):
            delta = actual["offset_us"] - reference["offset_us"]
            # Allow polling and separately sampled wall-clock origins. Do not infer CPU timing.
            require(abs(delta) <= 100_000, "Unaligned removal in " + name)
            aligned.append(dict(previous=reference["previous"], returning=reference["returning"],
                                delta_us=delta,
                                device_count=actual["device_count"]))
        result[name] = dict(source_sha256=window["digest"], removals=aligned,
                            shared_lab_removals=len(rows) - len(keylab))
    return result


def summarize(sessions):
    removals = [row for item in sessions.values() for row in item["removals"]]
    return dict(aligned_removals=len(removals),
                largest_absolute_delta_us=max(abs(row["delta_us"]) for row in removals),
                shared_lab_removals=sum(item["shared_lab_removals"] for item in sessions.values()),
                by_previous_profile={
                    name: sorted(row["device_count"] for row in removals if row["previous"] == name)
                    for name in ("normal", "update")})


def collect():
    windows = recorded_windows()
    sessions = compare(windows, read_removals(windows))
    return dict(sessions=sessions, summary=summarize(sessions),
                osvc={name: cached_query(key) for name, key in revision_keys().items()},
                application_entry=None, processor_reset=None, bootloader_rejection=None)


if __name__ == "__main__":
    print(json.dumps(collect(), indent=2))

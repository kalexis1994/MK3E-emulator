"""Passive paired timing for the verified KeyLab update port, Windows x64 only."""
import argparse
import ctypes as c
import json
from hashlib import sha256
from pathlib import Path
import re
import runpy
import sys
import threading
import time

OUT = Path(__file__).resolve().parents[1] / "out"
LIMIT = 300


def prepare_comparison(reference, baseline, trigger):
    if reference is None:
        return None
    if baseline != "update" or trigger != "manifest":
        raise ValueError("Download comparison requires the Update manifestation monitor")
    module = runpy.run_path(str(Path(__file__).with_name("dfu_download_comparison.py")))
    return module["load_comparison"](reference)


def monitor(port, bus, device, tag, baseline="update", trigger="manifest", *, mcc_clock=False,
            compare_kle3=None):
    if sys.platform != "win32" or not sys.flags.isolated or not sys.flags.no_site:
        raise RuntimeError("Use isolated Windows Python with -I -S")
    if not re.fullmatch("[a-f0-9]{12}", tag) or not 1 <= port <= 255:
        raise ValueError("Invalid port or session")
    if not 1 <= bus <= 65535 or not 1 <= device <= 127:
        raise ValueError("Invalid capture filter")
    comparison = prepare_comparison(compare_kle3, baseline, trigger)
    traces = [OUT / (prefix + tag) for prefix in ("edges-", "status-")]
    if any(folder.exists() for folder in traces):
        raise ValueError("Use a fresh session")
    folder = OUT / ("paired-" + tag)
    folder.mkdir(exist_ok=False)
    run = runpy.run_path(str(Path(__file__).with_name("keylab_port_edges.py")))["run"]
    listen = runpy.run_path(str(Path(__file__).with_name("keylab_status.py")))["listen"]
    windows = runpy.run_path(str(Path(__file__).with_name("usb_activity_window.py")))
    activity = (windows["EnumerationWindow"]() if trigger == "enumeration"
                else windows["ActivityWindow"](trigger))
    precise_time = c.WinDLL("kernel32").GetSystemTimePreciseAsFileTime
    precise_time.argtypes = [c.POINTER(c.c_uint64)]
    precise_time.restype = None

    def system_us():
        ticks = c.c_uint64()
        precise_time(c.byref(ticks))
        return ticks.value // 10 - 11_644_473_600_000_000

    start = time.perf_counter_ns()
    origin_us = system_us()
    if mcc_clock:
        # Keep the absolute reference separate from portable USB reports.
        with (folder / "clock.json").open("x", encoding="ascii") as clock:
            json.dump(dict(origin_unix_us=origin_us), clock)
    errors = []

    def observe(function, args, kwargs):
        try:
            if function(*args, origin_us=origin_us, **kwargs):
                errors.append(function.__name__)
        except Exception as exc:
            errors.append(type(exc).__name__)

    workers = [threading.Thread(target=observe, args=(run, (port, tag), dict(baseline=baseline))),
               threading.Thread(target=observe, args=(listen, (bus, device, tag, False),
                                                      dict(activity=activity, comparison=comparison)))]
    maximum_skew = 0
    try:
        for worker in workers:
            worker.start()
        while all(t.is_alive() for t in workers) and not (folder / "stop").exists():
            elapsed = (time.perf_counter_ns() - start) // 1000
            skew = system_us() - origin_us - elapsed
            maximum_skew = max(maximum_skew, abs(skew))
            if maximum_skew > 5000 or elapsed >= LIMIT * 1_000_000:
                break
            time.sleep(.1)
    finally:
        for trace, worker in zip(traces, workers):
            for _ in range(40):
                if not worker.is_alive():
                    break
                if trace.is_dir():
                    (trace / "stop").touch(exist_ok=True)
                    break
                time.sleep(.05)
        for worker in workers:
            if worker.ident is not None:
                worker.join()
    digests = [sha256((trace / "events.jsonl").read_bytes()).hexdigest() for trace in traces]
    result = dict(baseline=baseline, clock="system-relative-us", max_skew_us=maximum_skew, errors=errors,
                  edges_sha256=digests[0], status_sha256=digests[1])
    (folder / "result.json").write_text(json.dumps(result), encoding="ascii")
    return int(bool(errors or maximum_skew > 5000))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("port", "bus", "device"):
        parser.add_argument("--" + option, type=int, required=True)
    parser.add_argument("--session", required=True)
    parser.add_argument("--mcc-clock", action="store_true", help="Keep a private clock reference for MCC")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--compare-kle3", type=Path, help="Compare observed DFU OUT bytes with a local 61-key member")
    mode.add_argument("--from-normal", action="store_true")
    mode.add_argument("--idle-window", action="store_true", help="Calibrate timing after the first idle status")
    mode.add_argument("--enumeration", action="store_true", help="Observe EP0 metadata on manual power cycles")
    args = parser.parse_args()
    baseline = "normal" if args.from_normal or args.enumeration else "update"
    trigger = "enumeration" if args.enumeration else "idle" if args.idle_window else "manifest"
    raise SystemExit(monitor(args.port, args.bus, args.device, args.session, baseline,
                             trigger, mcc_clock=args.mcc_clock, compare_kle3=args.compare_kle3))

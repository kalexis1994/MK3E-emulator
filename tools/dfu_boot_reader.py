"""Observe idle DFU state at fixed intervals, optionally after one manual Update restart."""
import argparse
import json
import struct
import sys
import time

if __package__:
    from . import dfu_idle_reader as idle, usb_descriptors as usb, watch_keylab_boot as boot
else:
    import dfu_idle_reader as idle
    import usb_descriptors as usb
    import watch_keylab_boot as boot

OFFSETS_MS = (0, 50, 250, 1000, 3000)


def wait_for_update(port_status, original_address, deadline, initial_stage="update"):
    """Only a sustained absence followed by the same verified address can arm the reader."""
    absent_since = None
    while time.perf_counter() < deadline:
        stage, address = port_status()
        now = time.perf_counter()
        if stage == "normal" and initial_stage == "normal" and absent_since is None:
            if address != original_address:
                raise ValueError("Unexpected normal address")
        elif stage == "update":
            if initial_stage == "normal" and (absent_since is None or now - absent_since < 0.25):
                raise ValueError("Missing sustained disconnect before Update")
            if address != original_address:
                raise ValueError("Address changed, stop and check the capture filter")
            if absent_since is not None and now - absent_since >= 0.25:
                return
            absent_since = None
        elif stage in ("disconnected", "unavailable"):
            if absent_since is None:
                absent_since = now
        elif stage in boot.DEVICES.values() or stage == "unrecognized":
            raise ValueError("Unexpected USB profile after restart")
        time.sleep(0.01)
    raise TimeoutError("No verified Update restart")


def sample(api, handle, still_connected, *, early_status=False):
    origin = time.perf_counter_ns()
    rows = []
    for offset in OFFSETS_MS:
        remaining = offset * 1_000_000 - (time.perf_counter_ns() - origin)
        if remaining > 0:
            time.sleep(remaining / 1_000_000_000)
        if not still_connected():
            raise ValueError("Port no longer matches the Update device")
        include_status = early_status or offset == OFFSETS_MS[-1]
        replies = idle.read_sequence(api, handle, include_status=include_status)
        rows.append(dict(target_ms=offset, replies=replies))
        if (include_status and len(replies) != 3) or any(
                reply["state"] != idle.DFU_IDLE for reply in replies):
            break
    return rows


def observe(restart, *, from_normal=False):
    idle.check_environment()
    initial_stage = "normal" if from_normal else "update"
    restart = restart or from_normal
    row, expected = idle.verified_profile(initial_stage)
    api = idle.load_reader()
    address = expected["address"]
    port = row["port"]
    with usb.hub_reader(row) as query:
        def port_status():
            try:
                return boot.connection(query(usb.GET_CONNECTION, struct.pack("<I", port), 4096), port)
            except (OSError, ValueError):
                # Windows may return an empty connection record while a port is unoccupied.
                return "unavailable", None

        def connected():
            return port_status() == ("update", address)

        if port_status() != (initial_stage, address):
            raise ValueError("Unexpected initial USB profile")
        if restart:
            print("Waiting for one manual Update restart", file=sys.stderr, flush=True)
            wait_for_update(port_status, address, time.perf_counter() + 150, initial_stage)
            deadline = time.perf_counter() + 3
            while True:
                idle.driver.success(api.TUSBAUDIO_EnumerateDevices())
                if api.TUSBAUDIO_GetDeviceCount() != 0:
                    break
                if time.perf_counter() >= deadline or not connected():
                    raise TimeoutError("No Arturia driver after restart")
                time.sleep(0.02)
            current = usb.capture(row, "update", include_address=True)
            usb.validate("update", current)
            if current["address"] != address or (not from_normal and current != expected):
                raise ValueError("Update profile changed")
            expected = current
        with idle.update_handle(api, expected["configuration"]) as handle:
            samples = sample(api, handle, connected, early_status=from_normal)
    if idle.update_profile() != (usb.port_key(row), expected):
        raise ValueError("USB profile changed during measurement")
    return dict(restart=restart, profile="update", samples=samples)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--after-restart", action="store_true", help="Wait for one manual Update reboot")
    mode.add_argument("--from-normal", action="store_true",
                      help="Wait for normal to Update and check status at every idle sample")
    args = parser.parse_args()
    print(json.dumps(observe(args.after_restart, from_normal=args.from_normal), indent=2))

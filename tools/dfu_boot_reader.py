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


def wait_for_update(port_status, original_address, deadline):
    """Only a sustained absence followed by the same verified address can arm the reader."""
    absent_since = None
    while time.perf_counter() < deadline:
        stage, address = port_status()
        now = time.perf_counter()
        if stage == "update":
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


def sample(api, handle, still_connected):
    origin = time.perf_counter_ns()
    rows = []
    for offset in OFFSETS_MS:
        remaining = offset * 1_000_000 - (time.perf_counter_ns() - origin)
        if remaining > 0:
            time.sleep(remaining / 1_000_000_000)
        if not still_connected():
            raise ValueError("Port no longer matches the Update device")
        replies = idle.read_sequence(api, handle, include_status=offset == OFFSETS_MS[-1])
        rows.append(dict(target_ms=offset, replies=replies))
        if any(reply["state"] != idle.DFU_IDLE for reply in replies):
            break
    return rows


def observe(restart):
    idle.check_environment()
    before = idle.update_profile()
    row, = [r for r in usb.targets() if r["id"] == usb.STOCK_ID and r["status"] == "OK"]
    if usb.port_key(row) != before[0]:
        raise ValueError("USB port changed")
    api = idle.load_reader()
    expected = before[1]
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

        if not connected():
            raise ValueError("Unexpected initial USB profile")
        if restart:
            print("Waiting for one manual Update restart", file=sys.stderr, flush=True)
            wait_for_update(port_status, address, time.perf_counter() + 150)
            deadline = time.perf_counter() + 3
            while True:
                idle.driver.success(api.TUSBAUDIO_EnumerateDevices())
                if api.TUSBAUDIO_GetDeviceCount() != 0:
                    break
                if time.perf_counter() >= deadline or not connected():
                    raise TimeoutError("No Arturia driver after restart")
                time.sleep(0.02)
            if boot.verify(row, "update") != (address, 27):
                raise ValueError("Update profile changed")
        with idle.update_handle(api, expected["configuration"]) as handle:
            samples = sample(api, handle, connected)
    if idle.update_profile() != before:
        raise ValueError("USB profile changed during measurement")
    return dict(restart=restart, profile="update", samples=samples)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--after-restart", action="store_true", help="Wait for one manual Update reboot")
    print(json.dumps(observe(parser.parse_args().after_restart), indent=2))

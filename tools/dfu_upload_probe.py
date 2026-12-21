"""Request the start of the device-selected DFU file once. No address selection or OUT requests."""
import ctypes as c
import json
import os
from pathlib import Path
from tempfile import mkdtemp

if __package__:
    from . import dfu_idle_reader as idle
else:
    import dfu_idle_reader as idle

REQUEST_SIZE = 64
DFU_UPLOAD = 2
IDLE_SEQUENCE = ["02", "000000000200", "02"]


def first_block(api, handle):
    checks = idle.read_sequence(api, handle, True)
    if [row["reply_hex"] for row in checks] != IDLE_SEQUENCE:
        return dict(result="not_idle", checks=checks), b""
    received = idle.driver.UINT()
    data = (c.c_ubyte * REQUEST_SIZE)()
    code = api.TUSBAUDIO_ClassVendorRequestIn(
        handle, idle.INTERFACE_RECIPIENT, idle.CLASS_REQUEST, DFU_UPLOAD,
        0, 0, REQUEST_SIZE, data, c.byref(received), idle.TIMEOUT_MS)
    if received.value > REQUEST_SIZE:
        raise ValueError("Driver returned an invalid byte count")
    result = dict(checks=checks, request="DFU_UPLOAD", block=0, requested=REQUEST_SIZE,
                  driver_status=f"0x{code:08x}", reported_bytes=received.value)
    if code:
        result["result"] = "driver_error"
        return result, b""
    payload = bytes(data[:received.value])
    result["result"] = ("empty" if not payload else
                        "short" if len(payload) < REQUEST_SIZE else "full_block")
    try:
        result["after"] = idle.read_reply(api, handle, idle.Read.GETSTATE)
    except (RuntimeError, ValueError) as exc:
        result["state_error"] = str(exc)
    return result, payload


def observe():
    idle.check_environment()
    before = idle.update_profile()
    config = before[1]["configuration"]
    if bytes(config[-9:]) != bytes.fromhex("09 21 0b ff 00 40 00 1a 01"):
        raise ValueError("Unexpected upload capabilities")
    root = Path(os.environ["LOCALAPPDATA"]) / "KeyLab61Lab"
    root.mkdir(exist_ok=True)
    folder = Path(mkdtemp(prefix="dfu-read-", dir=root))
    api = idle.load_reader()
    with idle.update_handle(api, config) as handle:
        report, payload = first_block(api, handle)
    if payload:
        with (folder / "response.bin").open("xb") as out:
            out.write(payload)
    report["profile_stable"] = idle.update_profile() == before
    with (folder / "report.json").open("x", encoding="ascii") as out:
        json.dump(report, out, indent=2)
    print(folder)
    print(json.dumps(report))


if __name__ == "__main__":
    observe()

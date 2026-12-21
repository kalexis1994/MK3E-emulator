"""Read the KeyLab Update state through the installed Windows driver with MCC closed."""
import argparse
from contextlib import contextmanager
import ctypes as c
from enum import Enum
from hashlib import sha256
import json
from pathlib import Path
import subprocess

if __package__:
    from . import driver_readback as driver, usb_descriptors as usb
    from .keylab_status import decode_reply
else:
    import driver_readback as driver
    import usb_descriptors as usb
    from keylab_status import decode_reply

DRIVER_SHA256 = "080dcd2262548dfe6be3bb1cd28004bb3e1508188aec06ec507e0cd523aa0783"
INTERFACE_RECIPIENT = 1
CLASS_REQUEST = 1
TIMEOUT_MS = 1000
DFU_IDLE = 2


class Read(Enum):
    GETSTATE = (5, 1)
    GETSTATUS = (3, 6)


def check_environment():
    import winreg
    import os
    command = r"""
    $ErrorActionPreference = 'Stop'
    if (Get-Process -Name 'MIDI Control Center' -ErrorAction SilentlyContinue) { throw 'Close MCC first' }
    if ((Get-Service -Name arturiausbmidi).Status -ne 'Running') { throw 'Driver not active' }
    """
    subprocess.run(["pwsh", "-NoProfile", "-Command", command], check=True)
    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Services\arturiausbmidi") as key:
        path = winreg.QueryValueEx(key, "ImagePath")[0]
    path = Path(path.replace(r"\SystemRoot", os.environ["SystemRoot"]))
    if path.name.lower() != "arturiausbmidi.sys" or sha256(path.read_bytes()).hexdigest() != DRIVER_SHA256:
        raise ValueError("Unexpected kernel driver")


def verified_profile(stage):
    devices = [row for row in usb.targets() if row["id"] == usb.STOCK_ID]
    if len(devices) != 1 or devices[0]["status"] != "OK":
        raise ValueError("Expected exactly one healthy KeyLab")
    row = devices[0]
    sample = usb.capture(row, stage, include_address=True)
    usb.validate(stage, sample)
    return row, sample


def update_profile():
    row, sample = verified_profile("update")
    return usb.port_key(row), sample


def read_reply(api, handle, request):
    if not isinstance(request, Read):
        raise ValueError("Expected a fixed DFU read")
    code, length = request.value
    received = driver.UINT()
    data = (c.c_ubyte * length)()
    # Both wIndex (interface 0) and wValue are zero for these two reads.
    driver.success(api.TUSBAUDIO_ClassVendorRequestIn(
        handle, INTERFACE_RECIPIENT, CLASS_REQUEST, code, 0, 0, length, data,
        c.byref(received), TIMEOUT_MS))
    if received.value != length:
        raise ValueError("Incomplete DFU response")
    payload = bytes(data)
    fields = decode_reply(request.name, payload)
    if fields["state"] > 10:
        raise ValueError("Invalid DFU state")
    return dict(event=request.name, reply_hex=payload.hex(), **fields)


def read_sequence(api, handle, include_status):
    first = read_reply(api, handle, Read.GETSTATE)
    rows = [first]
    if include_status and first["state"] == DFU_IDLE:
        status = read_reply(api, handle, Read.GETSTATUS)
        rows.append(status)
        if status["state"] == DFU_IDLE and status["status"] == 0 and status["poll_ms"] == 0 and status["string_index"] == 0:
            rows.append(read_reply(api, handle, Read.GETSTATE))
    return rows


@contextmanager
def update_handle(api, configuration):
    driver.success(api.TUSBAUDIO_EnumerateDevices())
    if api.TUSBAUDIO_GetDeviceCount() != 1:
        raise ValueError("Ambiguous Arturia device")
    handle, mode, size = driver.UINT(), driver.UINT(), driver.UINT()
    driver.success(api.TUSBAUDIO_OpenDeviceByIndex(0, c.byref(handle)))
    try:
        driver.success(api.TUSBAUDIO_GetDeviceUsbMode(handle, c.byref(mode)))
        buf = c.create_string_buffer(4096)
        driver.success(api.TUSBAUDIO_GetUsbConfigDescriptor(handle, buf, len(buf), c.byref(size)))
        if mode.value != 1 or size.value != 27 or buf.raw[:27] != bytes(configuration):
            raise ValueError("Expected the verified Update interface")
        yield handle
    finally:
        driver.success(api.TUSBAUDIO_CloseDevice(handle))


def query_device(api, configuration, include_status):
    with update_handle(api, configuration) as handle:
        return read_sequence(api, handle, include_status)


def load_reader():
    api = driver.load_driver()
    function = api.TUSBAUDIO_ClassVendorRequestIn
    function.argtypes = [driver.UINT, driver.UINT, c.c_ubyte, c.c_ubyte,
                         c.c_uint16, c.c_uint16, c.c_uint16, c.POINTER(c.c_ubyte),
                         driver.OUTPUT, driver.UINT]
    function.restype = driver.UINT
    return api


def observe(include_status=False):
    check_environment()
    before = update_profile()
    rows = query_device(load_reader(), before[1]["configuration"], include_status)
    if update_profile() != before:
        raise ValueError("Device changed during observation")
    return dict(stage="update", profile_stable=True, replies=rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--idle-status", action="store_true", help="Also read status if GETSTATE returns dfuIDLE")
    print(json.dumps(observe(parser.parse_args().idle_status), indent=2))

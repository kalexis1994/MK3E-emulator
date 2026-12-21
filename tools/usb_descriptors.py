"""Read selected USB descriptors via the Windows hub. No firmware transfers."""
import argparse
from contextlib import contextmanager
import ctypes as ct
from ctypes import wintypes as wt
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import uuid

if __package__:
    from . import usb_entry_marker as marker
else:
    import usb_entry_marker as marker

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out"
HUB_GUID = uuid.UUID("f18a0e88-c30c-11d0-8815-00a0c906bed8").bytes_le
# Windows SDK usbiodef.h and usbioctl.h, FILE_DEVICE_USB, METHOD_BUFFERED.
GET_CONNECTION = (0x22 << 16) | (274 << 2)
GET_DESCRIPTOR = (0x22 << 16) | (260 << 2)
STOCK_ID = "VID_1C75&PID_028C"
PRIVATE_ID = "VID_1209&PID_0001"
# Shared in-house test ID. Check the full layout before requesting strings.
PRIVATE_DEVICE = bytes.fromhex("12 01 00 02 00 00 00 40 09 12 01 00 00 01 01 02 00 01")
PRIVATE_CONFIG = bytes.fromhex("""
    09 02 7c 00 03 01 03 80 32 09 04 00 00 02 ff 00 00 00
    07 05 01 02 40 00 00 07 05 81 02 40 00 00
    09 04 01 00 00 01 01 00 00 09 24 01 00 01 09 00 01 02
    09 04 02 00 02 01 03 00 00 07 24 01 00 01 41 00
    06 24 02 01 01 00 06 24 02 02 02 00
    09 24 03 01 03 01 02 01 00 09 24 03 02 04 01 01 01 00
    09 05 02 02 40 00 00 00 00 05 25 01 01 01
    09 05 82 02 40 00 00 00 00 05 25 01 01 03
""")
SMALL_MIDI_CONFIG = bytes.fromhex("""
    09 02 65 00 02 01 00 80 32
    09 04 00 00 00 01 01 00 00 09 24 01 00 01 09 00 01 01
    09 04 01 00 02 01 03 00 00 07 24 01 00 01 41 00
    06 24 02 01 01 00 06 24 02 02 02 00
    09 24 03 01 03 01 02 01 00 09 24 03 02 04 01 01 01 00
    09 05 01 02 40 00 00 00 00 05 25 01 01 01
    09 05 81 02 40 00 00 00 00 05 25 01 01 03
""")
PRIVATE_LABELS = {
    "SMALL 256 KiB single", "SMALL 256 KiB dual 1-2", "SMALL 256 KiB dual 2-1",
    "SMALL 512 KiB dual 1-2", "SMALL 512 KiB dual 2-1", "SMALL geometry unknown",
}


def targets():
    # Keep instance paths local. Never request the serial string descriptor.
    command = r"""
    $ErrorActionPreference = 'Stop'
    Get-PnpDevice -PresentOnly | Where-Object {
        $_.InstanceId -match '^USB\\(VID_1C75&PID_028C|VID_1209&PID_0001)\\'
    } | ForEach-Object {
        $props = $_ | Get-PnpDeviceProperty -KeyName DEVPKEY_Device_Parent,DEVPKEY_Device_Address
        $p = @{}
        foreach ($item in $props) { $p[$item.KeyName]=$item.Data }
        [pscustomobject]@{parent=$p.DEVPKEY_Device_Parent;port=$p.DEVPKEY_Device_Address;
            id=($_.InstanceId -split '\\')[1];status=$_.Status}
    } | ConvertTo-Json -AsArray -Compress
    """
    raw = subprocess.check_output(["pwsh", "-NoProfile", "-Command", command], text=True)
    return json.loads(raw or "[]")


def port_key(row):
    # Local comparison token for this hub and port, never stored in captures.
    return hashlib.sha256(f"{row['parent']}#{row['port']}".encode()).hexdigest()


def hub_path(parent):
    cm = ct.WinDLL("cfgmgr32")
    get_list = cm.CM_Get_Device_Interface_ListW
    get_list.argtypes = [ct.c_void_p, wt.LPCWSTR, wt.LPWSTR, wt.ULONG, wt.ULONG]
    names = ct.create_unicode_buffer(32768)
    status = get_list(HUB_GUID, parent, names, len(names), 0)
    if status or not names.value or names[len(names.value)+1] != "\0":
        raise RuntimeError(f"Expected one parent USB hub interface, CM status {status}")
    return names.value


@contextmanager
def hub_reader(row):
    k = ct.WinDLL("kernel32", use_last_error=True)
    k.CreateFileW.argtypes = [wt.LPCWSTR, wt.DWORD, wt.DWORD, ct.c_void_p,
                              wt.DWORD, wt.DWORD, wt.HANDLE]
    k.CreateFileW.restype = wt.HANDLE
    k.DeviceIoControl.argtypes = [wt.HANDLE, wt.DWORD, ct.c_void_p, wt.DWORD, ct.c_void_p,
                                  wt.DWORD, ct.POINTER(wt.DWORD), ct.c_void_p]
    k.CloseHandle.argtypes = [wt.HANDLE]
    # Zero desired access, share read/write, OPEN_EXISTING. No device handle.
    hub = k.CreateFileW(hub_path(row["parent"]), 0, 3, None, 3, 0, None)
    if hub == wt.HANDLE(-1).value:
        raise ct.WinError(ct.get_last_error())

    def query(code, request, capacity):
        if code not in (GET_CONNECTION, GET_DESCRIPTOR):
            raise ValueError("Unsupported hub request")
        buf = ct.create_string_buffer(request, capacity)
        returned = wt.DWORD()
        if not k.DeviceIoControl(hub, code, buf, capacity, buf, capacity, ct.byref(returned), None):
            raise ct.WinError(ct.get_last_error())
        return buf.raw[:returned.value]

    try:
        yield query
    finally:
        k.CloseHandle(hub)


def capture(row, stage, *, probe_language=False, include_address=False, public_labels=False,
            conventional_labels=False):
    if conventional_labels and (stage not in ("update", "normal") or not public_labels):
        raise ValueError("Additional labels require a verified public profile")
    entry = stage == marker.STAGE
    private = entry or stage in ("private-test", "small-midi")
    port = row["port"]
    address = None

    def device():
        nonlocal address
        info = query(GET_CONNECTION, struct.pack("<I", port), 4096)
        if len(info) < 35 or info[4:6] != b"\x12\x01" or struct.unpack_from("<I", info, 31)[0] != 1:
            raise ValueError("Port has no connected USB device")
        data = info[4:22]
        vid, pid = struct.unpack_from("<HH", data, 8)
        if f"VID_{vid:04X}&PID_{pid:04X}" != row["id"] or data[17] != 1:
            raise ValueError("Unexpected device on selected port or configuration count")
        current = struct.unpack_from("<H", info, 25)[0]
        if include_address and (not 1 <= current <= 127 or address not in (None, current)):
            raise ValueError("Unstable USB address")
        address = current
        return data

    def config(size):
        # Standard device-to-host GET_DESCRIPTOR, CONFIGURATION index 0 only.
        setup = struct.pack("<IBBHHH", port, 0x80, 6, 0x0200, 0, size)
        result = query(GET_DESCRIPTOR, setup, 12 + size)[12:]
        if len(result) != size or result[:2] != b"\x09\x02":
            raise ValueError("Short or invalid USB configuration")
        return result

    def string_descriptor(index, language):
        allowed = (1, 2, 3) if private else (0, 6)
        if public_labels and not private:
            allowed = (0, 1, 2, 4, 5, 6) if conventional_labels else (0, 1, 2, 6)
        if conventional_labels and stage == "normal":
            allowed += tuple(range(7, 15))
        if index not in allowed or (index != 0 and index == first[16]):
            raise ValueError("Unexpected string index")
        setup = struct.pack("<IBBHHH", port, 0x80, 6, 0x0300 | index, language, 255)
        data = query(GET_DESCRIPTOR, setup, 267)[12:]
        if len(data) < 4 or data[1] != 3 or not 4 <= data[0] <= len(data) or data[0] % 2:
            raise ValueError("Malformed string descriptor")
        return data[2:data[0]]

    with hub_reader(row) as query:
        first = device()
        header = config(9)
        total = int.from_bytes(header[2:4], "little")
        if not 9 <= total <= 4096:
            raise ValueError("Unsupported descriptor length")
        full = config(total)
        if full[:9] != header or first != device():
            raise ValueError("USB device changed while reading")
        result = {"device": list(first), "configuration": list(full)}
        if include_address:
            result["address"] = address
        if probe_language and stage == "normal":
            # A configuration can be served by the Windows hub cache.
            # Request only the supported language list for trace calibration.
            if not string_descriptor(0, 0) or first != device():
                raise ValueError("Language-list calibration failed")
        if private:
            if stage == "small-midi":
                if (first, full) != (PRIVATE_DEVICE, SMALL_MIDI_CONFIG):
                    raise ValueError("Unexpected SMALL USB layout")
                result["manufacturer"] = string_descriptor(1, 0x0409).decode("utf-16-le")
                result["product"] = string_descriptor(2, 0x0409).decode("utf-16-le")
                if first != device():
                    raise ValueError("USB device changed while reading labels")
                return result
            expected = (marker.DEVICE, marker.CONFIGURATION) if entry else (PRIVATE_DEVICE, PRIVATE_CONFIG)
            if (first, full) != expected:
                raise ValueError("Shared PID has a different descriptor layout")
            for index, key in enumerate(("manufacturer", "product", "configuration_name"), 1):
                result[key] = string_descriptor(index, 0x0409).decode("utf-16-le")
            if entry:
                result["next_configuration_name"] = string_descriptor(3, 0x0409).decode("utf-16-le")
            if first != device():
                raise ValueError("USB device changed while reading labels")
        if public_labels and not private:
            name = "physical-update-usb.json" if stage == "update" else "physical-usb.json"
            reference = json.loads((ROOT / "tests/fixtures" / name).read_bytes())
            if any(reference[k] != result[k] for k in ("device", "configuration")):
                raise ValueError("Unexpected device before public label reads")
            languages = string_descriptor(0, 0)
            result["languages"] = [lang for lang, in struct.iter_unpack("<H", languages)]
            for key, index in (("manufacturer", first[14]), ("product", first[15]),
                               ("interface_label", full[17])):
                result[key] = string_descriptor(index, result["languages"][0]).decode("utf-16-le")
            if conventional_labels:
                if result["languages"] != [0x409]:
                    raise ValueError("Unexpected USB language")
                result["additional_labels"] = [
                    dict(index=i, text=string_descriptor(i, 0x409).decode("utf-16-le"))
                    for i in (4, 5)
                ]
                if stage == "normal":
                    result["midi_labels"] = [
                        dict(index=i, text=string_descriptor(i, 0x409).decode("utf-16-le"))
                        for i in range(7, 15)
                    ]
            if first != device():
                raise ValueError("USB device changed while reading public labels")
        elif (stage == "update" and len(full) == 27 and first[12:14] == b"\x00\x02"
                and full[9:18] == bytes([9, 4, 0, 0, 0, 254, 1, 2, 6]) and first[16] != 6):
            language = int.from_bytes(string_descriptor(0, 0)[:2], "little")
            result["interface_label"] = string_descriptor(6, language).decode("utf-16-le")
            if first != device():
                raise ValueError("USB device changed while reading label")
        return result


def validate(stage, result):
    if stage == "small-midi":
        if (bytes(result["device"]), bytes(result["configuration"]), result["manufacturer"], result["product"]) != (
                PRIVATE_DEVICE, SMALL_MIDI_CONFIG, "RackForge", "RackForge SMALL MIDI"):
            raise ValueError("Unexpected SMALL display identity")
        return
    if stage == "private-test":
        if (result.get("device") != list(PRIVATE_DEVICE)
                or result.get("configuration") != list(PRIVATE_CONFIG)
                or result.get("manufacturer") != "RackForge"
                or result.get("product") != "RackForge SMALL Lab"
                or result.get("configuration_name") not in PRIVATE_LABELS):
            raise SystemExit("Unexpected private test descriptors")
        return
    name = "physical-update-usb.json" if stage == "update" else "physical-usb.json"
    fixture = json.loads((ROOT / "tests/fixtures" / name).read_text())
    keys = ["device", "configuration"]
    if stage == "update":
        keys.append("interface_label")
    if any(result.get(k) != fixture[k] for k in keys):
        raise SystemExit(f"USB descriptors differ from the {stage} reference")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=["normal", "update", "restored", "private-test", "small-midi"])
    stage = parser.parse_args().stage
    OUT.mkdir(exist_ok=True)
    token = OUT / "usb-location.local"
    if stage != "normal" and not token.is_file():
        raise SystemExit("Missing port token from a normal capture")
    expected = None if stage == "normal" else token.read_text()
    required = PRIVATE_ID if stage in ("private-test", "small-midi") else STOCK_ID
    matches = [r for r in targets() if r["id"] == required
               and (expected is None or port_key(r) == expected)]
    if len(matches) != 1:
        raise SystemExit("Expected one KeyLab on the selected port")
    row = matches[0]
    result = capture(row, stage)
    validate(stage, result)
    if stage == "normal":
        token.write_text(port_key(row))
    (OUT / f"usb-{stage}.json").write_text(json.dumps(result) + "\n")
    if stage == "restored":
        token.unlink()
    print(stage, row["id"], row["status"], "matches reference")
    print(json.dumps(result))


if __name__ == "__main__":
    main()

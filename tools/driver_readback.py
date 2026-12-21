"""Compare public KeyLab labels and the installed Arturia driver without starting an update."""
import argparse
import ctypes as c
from hashlib import sha256
import json
from pathlib import Path
import time

if __package__:
    from . import usb_descriptors as usb
else:
    import usb_descriptors as usb

DRIVER = Path(r"C:\Program Files\Arturia\USBMidiDriver\x64\arturiausbmidiapi_x64.dll")
DRIVER_HASH = "0d03da6c7a530c70fd0db18675e26cdd8ab74e3772e2d686201c73704f2b15ab"
UINT = c.c_uint32
OUTPUT = c.POINTER(UINT)


def load_driver():
    if c.sizeof(c.c_void_p) != 8 or sha256(DRIVER.read_bytes()).hexdigest() != DRIVER_HASH:
        raise ValueError("Different driver API binary or architecture")
    api = c.WinDLL(str(DRIVER), winmode=0x900)
    for name, args in {
        "GetApiVersion": [], "GetDfuStatus": [OUTPUT]*4, "EnumerateDevices": [],
        "GetDeviceCount": [], "OpenDeviceByIndex": [UINT, OUTPUT],
        "GetDeviceUsbMode": [UINT, OUTPUT], "GetUsbConfigDescriptor": [UINT, c.c_void_p, UINT, OUTPUT],
        "GetUsbStringDescriptorString": [UINT, c.c_ubyte, UINT, c.c_wchar_p, UINT],
        "CloseDevice": [UINT],
    }.items():
        function = getattr(api, "TUSBAUDIO_" + name)
        function.argtypes = args
        function.restype = UINT
    if api.TUSBAUDIO_GetApiVersion() != 0x5000d:
        raise ValueError("Unexpected API version")
    return api


def success(code):
    if code:
        raise RuntimeError(f"Arturia driver returned {code:#x}")


def driver_snapshot(sample):
    config = sample["configuration"]
    api = load_driver()
    local = [UINT(0xffffffff) for _ in range(4)]
    success(api.TUSBAUDIO_GetDfuStatus(*[c.byref(word) for word in local]))
    success(api.TUSBAUDIO_EnumerateDevices())
    if api.TUSBAUDIO_GetDeviceCount() != 1:
        raise ValueError("Expected one device in the Arturia driver")
    handle, mode, size = UINT(), UINT(), UINT()
    buf = c.create_string_buffer(4096)
    success(api.TUSBAUDIO_OpenDeviceByIndex(0, c.byref(handle)))
    try:
        success(api.TUSBAUDIO_GetDeviceUsbMode(handle, c.byref(mode)))
        success(api.TUSBAUDIO_GetUsbConfigDescriptor(handle, buf, len(buf), c.byref(size)))
        if size.value != len(config) or buf.raw[:size.value] != bytes(config):
            raise ValueError("Driver and hub profiles differ")
        if sample["languages"] != [0x409] or bytes(sample["device"])[14:17] != bytes([1, 2, 3]) or config[17] != 6:
            raise ValueError("Unexpected public string layout")
        for index, key in ((1, "manufacturer"), (2, "product"), (6, "interface_label")):
            text = c.create_unicode_buffer(256)
            success(api.TUSBAUDIO_GetUsbStringDescriptorString(handle, index, 0x409, text, len(text)))
            if text.value != sample[key]:
                raise ValueError("Driver and hub labels differ")
        return dict(api_version="5.13", run_mode=mode.value, configuration_matches=True, labels_match=True,
                    local_operation_fields=[word.value for word in local])
    finally:
        success(api.TUSBAUDIO_CloseDevice(handle))


def observe(stage):
    row, = [r for r in usb.targets() if r["id"] == usb.STOCK_ID and r["status"] == "OK"]
    def read():
        sample = usb.capture(row, stage, include_address=True, public_labels=True)
        usb.validate(stage, sample)
        return sample

    before = read()
    time.sleep(0.25)
    driver = driver_snapshot(before)
    time.sleep(0.25)
    if read() != before:
        raise ValueError("USB profile changed during observation")
    return dict(stage=stage, driver=driver, **{key: before[key] for key in
                ("manufacturer", "product", "languages", "interface_label")})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=["normal", "update"])
    print(json.dumps(observe(parser.parse_args().stage), indent=2))

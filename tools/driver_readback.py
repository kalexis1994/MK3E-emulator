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
        expected = {1: sample["manufacturer"], 2: sample["product"], 6: sample["interface_label"]}
        if "additional_labels" in sample:
            labels = sample["additional_labels"]
            if [row["index"] for row in labels] != [4, 5]:
                raise ValueError("Unexpected additional labels")
            expected.update({row["index"]: row["text"] for row in labels})
        if "midi_labels" in sample:
            labels = sample["midi_labels"]
            if len(config) != 215 or [row["index"] for row in labels] != list(range(7, 15)):
                raise ValueError("Unexpected MIDI labels")
            expected.update({row["index"]: row["text"] for row in labels})
        for index, value in expected.items():
            text = c.create_unicode_buffer(256)
            success(api.TUSBAUDIO_GetUsbStringDescriptorString(handle, index, 0x409, text, len(text)))
            if text.value != value:
                raise ValueError("Driver and hub labels differ")
        return dict(api_version="5.13", run_mode=mode.value, configuration_matches=True, labels_match=True,
                    local_operation_fields=[word.value for word in local])
    finally:
        success(api.TUSBAUDIO_CloseDevice(handle))


def observe(stage, conventional_labels=False):
    row, = [r for r in usb.targets() if r["id"] == usb.STOCK_ID and r["status"] == "OK"]
    def read():
        sample = usb.capture(row, stage, include_address=True, public_labels=True,
                             conventional_labels=conventional_labels)
        usb.validate(stage, sample)
        return sample

    before = read()
    time.sleep(0.25)
    driver = driver_snapshot(before)
    time.sleep(0.25)
    if read() != before:
        raise ValueError("USB profile changed during observation")
    keys = ["manufacturer", "product", "languages", "interface_label"]
    if conventional_labels:
        keys.append("additional_labels")
        if stage == "normal":
            keys.append("midi_labels")
    return dict(stage=stage, driver=driver, **{key: before[key] for key in keys})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", choices=["normal", "update"])
    parser.add_argument("--conventional-labels", action="store_true", help="Check strings 4 and 5 and advertised normal MIDI labels")
    args = parser.parse_args()
    print(json.dumps(observe(args.stage, args.conventional_labels), indent=2))

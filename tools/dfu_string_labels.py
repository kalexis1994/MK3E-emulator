"""Compare advertised Update labels and the two conventional ST USB string slots."""
import ctypes as c
import json

if __package__:
    from . import dfu_idle_reader as idle
else:
    import dfu_idle_reader as idle

LANGUAGE = 0x0409
ADVERTISED = {1: "Arturia", 2: "Keylab Essential 3 DFU", 6: "MCU Flash"}
OPTIONAL = (4, 5)


def read_label(api, handle, index):
    if index not in ADVERTISED and index not in OPTIONAL:
        raise ValueError("Unexpected string index")
    text = c.create_unicode_buffer(256)
    result = api.TUSBAUDIO_GetUsbStringDescriptorString(handle, index, LANGUAGE, text, len(text))
    if result:
        if index in ADVERTISED:
            idle.driver.success(result)
        return dict(index=index, driver_error=f"0x{result:08x}")
    value = text.value
    if len(value.encode("utf-16-le")) > 252 or not value.isprintable():
        raise ValueError("Malformed string")
    if index in ADVERTISED and ADVERTISED[index] != value:
        raise ValueError("Unexpected Update label")
    return dict(index=index, text=value)


def require_idle(api, handle):
    reply = idle.read_reply(api, handle, idle.Read.GETSTATE)
    if reply["state"] != idle.DFU_IDLE:
        raise ValueError(f"Stopping in DFU state {reply['state']}")
    return reply


def read_labels(api, handle, profile):
    device, config = profile["device"], profile["configuration"]
    if device[14:17] != [1, 2, 3] or len(config) != 27 or config[6] != 2 or config[17] != 6:
        raise ValueError("Unexpected Update string layout")
    initial = require_idle(api, handle)
    known = [read_label(api, handle, index) for index in ADVERTISED]
    optional = []
    for index in OPTIONAL:
        label = read_label(api, handle, index)
        label["state_after"] = require_idle(api, handle)
        optional.append(label)
    return dict(initial=initial, advertised=known, optional=optional)


def observe():
    idle.check_environment()
    before = idle.update_profile()
    api = idle.load_reader()
    with idle.update_handle(api, before[1]["configuration"]) as handle:
        result = read_labels(api, handle, before[1])
    if idle.update_profile() != before:
        raise ValueError("USB profile changed during observation")
    return dict(profile="update", language=LANGUAGE, profile_stable=True, **result)


if __name__ == "__main__":
    print(json.dumps(observe(), indent=2))

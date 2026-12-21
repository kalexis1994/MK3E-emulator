"""RF 05 recognition. Shared test VID/PID alone never constitutes a match."""
import re

# https://pid.codes/1209/0001/ is private testing only. Never redistribute devices.
DEVICE = bytes.fromhex("12 01 00 02 00 00 00 40 09 12 01 00 05 00 01 02 00 01")
CONFIGURATION = bytes.fromhex("09 02 12 00 01 01 03 80 32 09 04 00 00 00 ff 00 00 00")
STAGE = "usb-entry-005"
PATTERN = re.compile(r"RF05-(0[01])-(0[0-3])-([0-3][0-9A-F])-([0-9A-F]{4})")


def parse(label):
    match = PATTERN.fullmatch(label)
    if not match:
        raise ValueError("Invalid entry state label")
    return tuple(int(field, 16) for field in match.groups())


def witness(result):
    if (result.get("device") != list(DEVICE)
            or result.get("configuration") != list(CONFIGURATION)
            or result.get("manufacturer") != "RackForge"
            or result.get("product") != "RackForge Entry 0.0.5"):
        raise ValueError("Unexpected RF 05 profile")
    first = parse(result.get("configuration_name", ""))
    second = parse(result.get("next_configuration_name", ""))
    if first[:3] != second[:3] or (second[3] - first[3]) % 65536 != 1:
        raise ValueError("Missing consecutive entry reads")
    return dict(primask=first[0], control=first[1], ipsr=first[2],
                first_read=first[3], second_read=second[3])

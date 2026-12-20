"""Compare the local MCC device profile with saved USB captures. No I/O to the keyboard."""
import json
import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "out"
SKU = "keylab-essential-61-mk3"


def describe(snapshot, expected):
    device, config = bytes(snapshot["device"]), bytes(snapshot["configuration"])
    if (len(device) != 18 or device[:2] != b"\x12\x01" or len(config) < 9
            or config[:2] != b"\x09\x02" or int.from_bytes(config[2:4], "little") != len(config)):
        raise ValueError("Invalid USB snapshot")
    ids = (int.from_bytes(device[8:10], "little"), int.from_bytes(device[10:12], "little"))
    interfaces = []
    cursor = 9
    while cursor < len(config):
        size = config[cursor]
        if size < 2 or cursor + size > len(config):
            raise ValueError("Invalid descriptor extent")
        item = config[cursor:cursor+size]
        if item[1] == 4:
            if size != 9 or item[3] != 0:
                raise ValueError("Unexpected interface layout")
            interfaces.append(list(item[5:8]))
        cursor += size
    if len(interfaces) != config[4]:
        raise ValueError("Interface count mismatch")
    return {"id": "%04X:%04X" % ids, "matches_mcc_id": ids == expected,
            "interfaces": interfaces, "advertises_dfu": [254, 1, 2] in interfaces,
            "advertises_midi_streaming": [1, 3, 0] in interfaces}


def compare(profile, normal, update, diagnostic):
    matches = [row for row in profile["alternatives"] if row["sku"] == SKU]
    if len(matches) != 1:
        raise ValueError("Ambiguous or missing MCC model")
    row = matches[0]
    updater = row["firmwareUpdater"]
    app = (profile["usbVendorId"], row["usbProductId"])
    target = (updater["updaterUsbVendorId"], updater["updaterUsbProductId"])
    modes = {"stock": describe(normal, app), "update": describe(update, target),
             "diagnostic_simulated": describe(diagnostic, app)}
    if not (modes["stock"]["matches_mcc_id"] and modes["update"]["matches_mcc_id"]
            and modes["stock"]["advertises_midi_streaming"] and modes["update"]["advertises_dfu"]
            and not modes["update"]["advertises_midi_streaming"]):
        raise ValueError("Stock captures disagree with the local profile or are interchanged")
    return {"scope": "offline identity and interface comparison only",
            "sku": SKU, "file_filter": updater["firmwareFilePattern"], "profiles": modes,
            "bootloader_entry_after_custom_boot_verified": False,
            "physical_installation_tested": False,
            "mcc_custom_package_acceptance": "unknown"}


def read(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def startup_evidence(profile, report):
    """Compare public profile labels with the static host trace, never runtime state."""
    rows = [row for row in profile["alternatives"] if row["sku"] == SKU]
    if len(rows) != 1 or rows[0]["usbProductId"] != 652:
        raise ValueError("Expected one KeyLab Essential 61 profile")
    updater = rows[0]["firmwareUpdater"]
    obs = report["startup_observations"]
    if (updater["name"] != "mfreak" or obs["manager"] != "MFreakDevManager"
            or obs["check_message_owner"] != "MFreakFWUpdater"
            or obs["model_literals_before_construction"] != ["MicroFreak", "microfreak"]):
        raise ValueError("Updater and static evidence do not match")
    return {
        "mcc_version": report["version"],
        "handler": updater["name"],
        "profile_name": profile["name"],
        "profile_name_matches_wait_literal": profile["name"] in obs["model_literals_before_construction"],
        "sku_matches_wait_literal": SKU in obs["model_literals_before_construction"],
        "manual_reboot_message_configured": bool(updater.get("userRebootMessage")),
        "runtime_wait_observed": False,
        "application_startup_confirmed_by_mcc": "unknown",
        "keyboard_loader_acceptance": "unknown",
    }


if __name__ == "__main__":
    resource = Path(os.environ["ProgramData"]) / "Arturia/MIDI Control Center/Resources"
    snapshots = ROOT / "tests/fixtures"
    usb = read(OUT / "private-usb/native-lcd.json")["usb_controller"]
    profile = read(resource / "Keylab3_Essential.json")
    result = compare(profile, read(snapshots / "physical-usb.json"),
                     read(snapshots / "physical-update-usb.json"), usb["simulated_descriptors"])
    status = OUT / "ghidra/mcc-status.json"
    if status.exists():
        host = read(status)
        if "startup_observations" in host:
            result["startup_evidence"] = startup_evidence(profile, host)
    path = OUT / "mcc-compatibility.json"
    path.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(path)

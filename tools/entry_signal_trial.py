"""Stage a pinned 61-key entry experiment locally. No device access."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .port_marker import matches
    from .bank_display_trial import ENTRY_DELAY, PORT_PULSE, ENTRY_SIGNAL, GPIO_DISPLAY, USB_ENTRY, prepare, require, verify
    from .stock_history import RELEASES
    from . import usb_entry_marker as marker
else:
    from port_marker import matches
    from bank_display_trial import ENTRY_DELAY, PORT_PULSE, ENTRY_SIGNAL, GPIO_DISPLAY, USB_ENTRY, prepare, require, verify
    from stock_history import RELEASES
    import usb_entry_marker as marker


def preserve(path, data):
    if not path.exists():
        with path.open("xb") as stream:
            stream.write(data)
    require(path.read_bytes() == data, f"Unexpected content at {path}")


EXPERIMENTS = {
    ENTRY_SIGNAL: ("entry-probe", "entry-signal.json", "two pad cycles then idle"),
    GPIO_DISPLAY: ("gpio-display-probe", "gpio-display.json", "fixed RF 04"),
    ENTRY_DELAY: ("entry-delay-probe", "entry-delay.json", "RF08 register countdown then five D+ pulses"),
    PORT_PULSE: ("port-pulse-probe", "port-pulse.json", "RF07 five D+ pulses then detached"),
    USB_ENTRY: ("usb-entry-probe", "usb-entry.json", "RF05 live USB entry counter"),
}


def stage(artifacts, official, build=ENTRY_SIGNAL):
    require(build in EXPERIMENTS, "Unknown entry experiment")
    destination = build.path.parent
    name, report_name, output = EXPERIMENTS[build]
    simulation = (destination.parent / report_name).read_bytes()
    report = json.loads(simulation)
    if build == ENTRY_DELAY:
        require(report["countdown"] == {
            "iterations": 1 << 26, "loop_instructions": 1 << 27, "assumed_max_core_mhz": 64,
            "conditional_minimum_us": 2097152, "flash_only": True, "clock_measured": False,
            "event_origin": "modeled_systick_start_after_countdown"
        } and report["image_bytes"] == build.length, "Unexpected RF 08 countdown")
    if build in (PORT_PULSE, ENTRY_DELAY):
        require(report["version"] == build.version and report["source"] == "unicorn"
                and report["timing"] == "modeled_systick_us"
                and report["entry_before_mmio"] is True and report["ends_detached"] is True
                and report["faults_checked"] == ["core_clock", "usb_clock", "timer_stall_on_first_pulse"]
                and report["events"][0]["time"] == 602000 and matches(report["events"]),
                "Unexpected pulse simulation")
    elif build == USB_ENTRY:
        require(report["version"] == build.version and report["reads_per_run"] == 3
                and report["clock_timeout_keeps_detached"] is True
                and report["device"] == list(marker.DEVICE)
                and report["configuration"] == list(marker.CONFIGURATION),
                "Unexpected USB entry simulation")
    elif build == GPIO_DISPLAY:
        require(report["version"] == build.version and report["sampling_edges"] == 16856
                and report["screen_sha256"] == "678bc11f9769c71618cddf0a035d9bce344a68e10e82a6b73ac20a7e956d1664",
                "Unexpected GPIO marker")
    else:
        report = report["entry_emulation"]
        require(report["frames_per_run"] == 6, "Unexpected pad sequence")
    require(report["payload_sha256"] == build.digest and report["successful_runs"] == 8,
            "Missing successful simulation of this build")
    stock = official.read_bytes()
    require(sha256(stock).hexdigest() == RELEASES["1.2.1"][1], "Unknown recovery archive")
    destination.mkdir(parents=True, exist_ok=True)
    recovery = destination / "recovery"
    recovery.mkdir(exist_ok=True)
    preserve(recovery / official.name, stock)
    preserve(destination / "simulation.json", simulation)
    for suffix, digest in (("bin", build.digest), ("elf", build.elf_digest)):
        data = (artifacts / f"{name}.{suffix}").read_bytes()
        require(sha256(data).hexdigest() == digest, f"Unreviewed {suffix} image")
        preserve(destination / f"probe.{suffix}", data)
    archive = prepare(build)
    result = verify(archive, build)
    result.update(recovery_sha256=RELEASES["1.2.1"][1], requires_stock_restore=True,
                  has_usb=build in (USB_ENTRY, PORT_PULSE, ENTRY_DELAY), has_lcd=build == GPIO_DISPLAY, intended_output=output)
    preserve(destination / "package.json", json.dumps(result, indent=2).encode())
    preserve(build.path, archive)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path)
    parser.add_argument("official", type=Path)
    selection = parser.add_mutually_exclusive_group()
    selection.add_argument("--gpio-display", dest="build", action="store_const", const=GPIO_DISPLAY)
    selection.add_argument("--usb-entry", dest="build", action="store_const", const=USB_ENTRY)
    selection.add_argument("--port-pulse", dest="build", action="store_const", const=PORT_PULSE)
    selection.add_argument("--entry-delay", dest="build", action="store_const", const=ENTRY_DELAY)
    parser.set_defaults(build=ENTRY_SIGNAL)
    options = parser.parse_args()
    print(json.dumps(stage(options.artifacts, options.official, options.build), indent=2))

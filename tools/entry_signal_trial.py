"""Stage a pinned 61-key entry experiment locally. No device access."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .bank_display_trial import ENTRY_SIGNAL, GPIO_DISPLAY, prepare, require, verify
    from .stock_history import RELEASES
else:
    from bank_display_trial import ENTRY_SIGNAL, GPIO_DISPLAY, prepare, require, verify
    from stock_history import RELEASES


def preserve(path, data):
    if not path.exists():
        with path.open("xb") as stream:
            stream.write(data)
    require(path.read_bytes() == data, f"Unexpected content at {path}")


def stage(artifacts, official, build=ENTRY_SIGNAL):
    require(build in (ENTRY_SIGNAL, GPIO_DISPLAY), "Unknown entry experiment")
    destination = build.path.parent
    display = build == GPIO_DISPLAY
    name = "gpio-display-probe" if display else "entry-probe"
    simulation = (destination.parent / ("gpio-display.json" if display else "entry-signal.json")).read_bytes()
    report = json.loads(simulation)
    if display:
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
                  has_usb=False, has_lcd=display, intended_output="fixed RF 04" if display else "two pad cycles then idle")
    preserve(destination / "package.json", json.dumps(result, indent=2).encode())
    preserve(build.path, archive)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path)
    parser.add_argument("official", type=Path)
    parser.add_argument("--gpio-display", action="store_true")
    options = parser.parse_args()
    print(json.dumps(stage(options.artifacts, options.official, GPIO_DISPLAY if options.gpio_display else ENTRY_SIGNAL), indent=2))

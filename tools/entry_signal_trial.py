"""Build the single reviewed 61-key pad experiment locally. No device access."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

if __package__:
    from .bank_display_trial import ENTRY_SIGNAL as BUILD, prepare, require, verify
    from .stock_history import RELEASES
else:
    from bank_display_trial import ENTRY_SIGNAL as BUILD, prepare, require, verify
    from stock_history import RELEASES


def preserve(path, data):
    if not path.exists():
        with path.open("xb") as stream:
            stream.write(data)
    require(path.read_bytes() == data, f"Unexpected content at {path}")


def stage(artifacts, official):
    destination = BUILD.path.parent
    simulation = (destination.parent / "entry-signal.json").read_bytes()
    report = json.loads(simulation)["entry_emulation"]
    require(report["payload_sha256"] == BUILD.digest and report["successful_runs"] == 8
            and report["frames_per_run"] == 6, "Missing successful simulation of this build")
    stock = official.read_bytes()
    require(sha256(stock).hexdigest() == RELEASES["1.2.1"][1], "Unknown recovery archive")
    destination.mkdir(parents=True, exist_ok=True)
    recovery = destination / "recovery"
    recovery.mkdir(exist_ok=True)
    preserve(recovery / official.name, stock)
    preserve(destination / "simulation.json", simulation)
    for suffix, digest in (("bin", BUILD.digest), ("elf", BUILD.elf_digest)):
        data = (artifacts / f"entry-probe.{suffix}").read_bytes()
        require(sha256(data).hexdigest() == digest, f"Unreviewed {suffix} image")
        preserve(destination / f"probe.{suffix}", data)
    archive = prepare(BUILD)
    result = verify(archive, BUILD)
    result.update(recovery_sha256=RELEASES["1.2.1"][1], requires_stock_restore=True,
                  has_usb=False, has_lcd=False, intended_output="two pad cycles then idle")
    preserve(destination / "package.json", json.dumps(result, indent=2).encode())
    preserve(BUILD.path, archive)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path)
    parser.add_argument("official", type=Path)
    options = parser.parse_args()
    print(json.dumps(stage(options.artifacts, options.official), indent=2))

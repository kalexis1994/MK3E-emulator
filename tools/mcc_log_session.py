"""Temporarily enable scoped logging for one manual MCC launch on Windows."""
from contextlib import contextmanager
from hashlib import sha256
import os
from pathlib import Path
import re
from tempfile import mkdtemp
import time

if __package__:
    from .mcc_host_image import MCC, MCC_HASH, require
else:
    from mcc_host_image import MCC, MCC_HASH, require

CONFIG_HASH = "7978b77e081f8498f1ad14ce8d4a6fef6789bceaff8297e95d4f1033128e7e5a"
CONFIG = Path(r"C:\ProgramData\Arturia\MIDI Control Center\Resources\log.conf")


def session_config(original, output):
    path = output.as_posix()
    require(re.fullmatch(r"[A-Za-z]:/[-A-Za-z0-9_./]+", path) and ".." not in path.split("/"),
            "MCC needs an absolute, single-token log path")
    replacements = {
        b"//OutputFile      LogMCC": b"OutputFile      " + path.encode("ascii"),
        b"//ExtendedFilename 0": b"ExtendedFilename 0",
        b"//DebugAllFlag    0": b"DebugAllFlag    0",
        b"init            warning": b"init            notice",
        b"exit            warning": b"exit            notice",
        b"download        notice": b"download        info\r\nusb             debug",
    }
    for before, after in replacements.items():
        require(original.count(before) == 1, "Unexpected logger configuration")
        original = original.replace(before, after)
    return original


@contextmanager
def temporary_config(target, folder, original, enabled):
    # A hard link preserves the original file, its timestamps and its ACL on the same volume.
    saved = folder / "original.conf"
    staged = target.with_name(folder.name + ".tmp")
    require(not target.is_symlink() and target.read_bytes() == original, "Configuration changed")
    os.link(target, saved)
    with staged.open("xb") as stream:
        stream.write(enabled)
    try:
        require(target.read_bytes() == original, "Configuration changed before activation")
        os.replace(staged, target)
        try:
            yield
        finally:
            require(target.read_bytes() == enabled and saved.read_bytes() == original,
                    "Concurrent edit detected. Preserved the original in the session folder")
            os.replace(saved, target)
            require(target.read_bytes() == original, "Configuration restoration failed")
    finally:
        staged.unlink(missing_ok=True)


def record_startup():
    require(os.name == "nt" and sha256(MCC.read_bytes()).hexdigest() == MCC_HASH, "Unexpected MCC build")
    original = CONFIG.read_bytes()
    require(sha256(original).hexdigest() == CONFIG_HASH, "Unexpected log.conf")
    root = Path(os.environ["LOCALAPPDATA"]) / "KeyLab61Lab"
    root.mkdir(exist_ok=True)
    folder = Path(mkdtemp(prefix="mcc-", dir=root))
    output = folder / "startup.log"
    enabled = session_config(original, output)
    print(folder, flush=True)
    with temporary_config(CONFIG, folder, original, enabled):
        print("Ready for one manual MCC start", flush=True)
        deadline = time.monotonic() + 180
        while time.monotonic() < deadline:
            if output.is_file() and output.stat().st_size:
                break
            time.sleep(0.25)
    print("Original configuration restored", flush=True)
    require(output.is_file() and output.stat().st_size > 0, "No output before timeout")


if __name__ == "__main__":
    record_startup()

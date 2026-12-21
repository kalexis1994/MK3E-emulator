"""Read-only comparison of MiniLab and KeyLab archive metadata. No USB access."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from struct import unpack_from
from zipfile import ZipFile

if __package__:
    from .port_edge_report import require
    from .stock_history import OUT, RELEASES
else:
    from port_edge_report import require
    from stock_history import OUT, RELEASES

MINILAB = Path(r"C:\ProgramData\Arturia\MIDI Control Center\Firmware\minilab-3_Firmware_Update_1.2.0.mnl3")
TRIALS = ("entry-signal-003", "gpio-display-004", "usb-entry-005", "port-pulse-007",
          "entry-delay-008", "logo-trial-61")


def check_member(image, pid):
    """Test the two additive checks documented in OpenLab's update-protocol.md."""
    require(len(image) >= 72, "Missing application vectors")
    vendor, product, number, length = unpack_from("<HHHI", image)
    require((vendor, product, number, length) == (0x1C75, pid, 0, len(image)-64),
            "Member metadata differs from the manifest or size")
    base, limit = unpack_from("<II", image, 12)
    stack, reset = unpack_from("<II", image, 64)
    return dict(product=pid, application_bytes=length, application_base=hex(base),
                vendor=vendor, declared_bytes=length, format_byte=image[11], last_address=limit,
                reserved_zero=not any(image[20:63]), initial_stack=stack, reset_vector=reset,
                header_sum_ok=sum(image[:64]) % 256 == 0,
                body_sum_ok=(sum(image[64:]) + image[10]) % 256 == 0)


def inspect_archive(path, expected_products, digest=None):
    raw = path.read_bytes()
    actual = sha256(raw).hexdigest()
    require(digest is None or digest == actual, "Unexpected reference archive")
    with ZipFile(BytesIO(raw)) as archive:
        manifest = json.loads(archive.read("info.json"))
        require(manifest["vendorid"] == "0x1C75" and manifest["method"] == "dfu", "Unexpected manifest")
        images = manifest["images"]
        require(sorted(int(row["productid"]) for row in images) == expected_products, "Wrong product set")
        members = [check_member(archive.read(row["file_name"]), int(row["productid"])) for row in images]
    return dict(archive_sha256=actual, archive_name=path.name, members=members)


def replay():
    keys = [588, 652, 716]
    stock = {version: inspect_archive(OUT / "stock-history" / name, keys, digest)
             for version, (name, digest) in RELEASES.items()}
    trials = {}
    for name in TRIALS:
        candidates = list((OUT / name).glob("*.kle3"))
        require(len(candidates) == 1, f"Expected one local archive in {name}")
        trials[name] = inspect_archive(candidates[0], keys if name == "logo-trial-61" else [652])
    return dict(minilab=inspect_archive(MINILAB, [523, 8715]), keylab=stock, trials=trials,
                loader_enforcement=None, physical_execution=None)


if __name__ == "__main__":
    print(json.dumps(replay(), indent=2))

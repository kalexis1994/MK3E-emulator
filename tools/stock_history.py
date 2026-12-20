"""Compare the five Arturia releases offline. --fetch only downloads missing references."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import struct
from urllib.request import urlopen
from zipfile import ZIP_STORED, ZipFile

OUT = Path(__file__).resolve().parents[1] / "out"
SOURCE = "https://www.arturia.com/support/downloads-manuals/product/keylab-essential-61-mk3"
ROOT = "https://www.arturia.com/api/download/products/keylab-essential-49-mk3/firmware/"
# Reproducibility pins from the official downloads, not signatures.
RELEASES = {
    "1.0.9": ("KeyLabEssential49mk3_Firmware_Update_1_0_9.kle3",
              "16d3339b696f843eb4e239d9d7cd7a0edc67ef03bd26c085380621ae8cc0d674"),
    "1.0.17": ("KeyLabEssential49mk3_Firmware_Update_1_0_17.kle3",
               "1b21324fc83c2a67d166193e2e119eb73e675685ac8798bbc8a330106ecceb63"),
    "1.1.6": ("KeyLabEssential49mk3_Firmware_Update_1_1_6.kle3",
              "57437d50e3a8707aa568cb3712926b2ddcc2edeee45d8fd3509a700739a37e18"),
    "1.1.9": ("Keylab_Essential_3__1_1_9.kle3",
              "eb4481a45e2df2776ccddb6c43251e51f10a314e5cfed7ed38a38619abb55807"),
    "1.2.1": ("Keylab_Essential_3__1_2_1.kle3",
              "c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93"),
}
BASE, START, STORAGE = 0x08000000, 0x08007800, 0x08037000
PAGE = 2048


def check(condition, message):
    if not condition:
        raise ValueError(message)


def inspect_member(member, product):
    check(len(member) >= 64 + 192, "Short header or vectors")
    vid, pid, index, size, opaque, base, limit = struct.unpack_from("<HHHIHII", member)
    check((vid, pid, index) == (0x1C75, product, 0), "Wrong target")
    check(base == START and limit == 0x0803FFF7, "Unexpected address fields")
    payload = member[64:]
    check(size == len(payload) and base + size <= STORAGE, "Outside application model")
    sp, reset = struct.unpack_from("<II", payload)
    check(sp == 0x20024000 and reset & 1 and base+192 <= reset-1 < base+size, "Bad vectors")
    end = base + size
    rounded = (end + PAGE - 1) // PAGE * PAGE
    return {
        "base": hex(base), "declared_limit": hex(limit), "application_bytes": size,
        "end_exclusive": hex(end), "stock_gap_to_modeled_storage": STORAGE - end,
        "erase_end_exclusive_if_2k": hex(rounded), "last_page_if_2k": (rounded-BASE)//PAGE-1,
        "stack": hex(sp), "reset": hex(reset), "opaque_0a": f"0x{opaque:04X}",
        "standard_dfu_suffix_marker": member[-8:-4] == b"UFD\x10",
        "application_sha256": sha256(payload).hexdigest(),
    }


def inspect_release(version, source):
    filename, digest = RELEASES[version]
    check(sha256(source).hexdigest() == digest, f"Reference mismatch {filename}")
    with ZipFile(BytesIO(source)) as archive:
        manifest = json.loads(archive.read("info.json"))
        check((manifest["version_number"], manifest["vendorid"], manifest["method"]) ==
              (version, "0x1C75", "dfu"), "Unexpected manifest")
        files = manifest["images"]
        check(sorted(int(x["productid"]) for x in files) == [588, 652, 716], "Product set")
        names = {"info.json", *(x["file_name"] for x in files)}
        check(len(names) == 4 and sorted(names) == sorted(archive.namelist()), "Unexpected ZIP entries")
        rows = {}
        for record in files:
            name = record["file_name"]
            product = int(record["productid"])
            check(record["image_num"] == 0 and archive.getinfo(name).compress_type == ZIP_STORED,
                  "Unexpected encoding")
            rows[product] = inspect_member(archive.read(name), product)
        check(all(row == rows[652] for row in rows.values()), "Different application metadata")
        return dict(rows[652], version=version, date=manifest["date"], url=ROOT+filename,
                    zip_sha256=digest, member_61=next(x["file_name"] for x in files
                                                    if int(x["productid"]) == 652))


def history(directory, fetch=False):
    rows = []
    for version, (name, _) in RELEASES.items():
        path = directory / name
        if not path.exists() and fetch:
            with urlopen(ROOT + name, timeout=30) as response:
                blob = response.read(1024*1024)
            row = inspect_release(version, blob)
            directory.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as dest:
                dest.write(blob)
        else:
            row = inspect_release(version, path.read_bytes())
        rows.append(row)
    check(len({r["application_sha256"] for r in rows}) == len(rows), "Duplicate application")
    return {"source": SOURCE, "releases": rows, "members_checked": 3*len(rows),
            "prefix_before_application_bytes": START-BASE,
            "application_first_page_if_2k": (START-BASE)//PAGE,
            "image_below_application_present": False, "physical_protection_verified": False,
            "wire_format_known": False, "custom_image_acceptance": "unknown", "flash_ready": False}


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--fetch", action="store_true")
    report = history(OUT / "stock-history", cli.parse_args().fetch)
    output = OUT / "stock-history.json"
    output.write_text(json.dumps(report, indent=2)+"\n", encoding="utf-8")
    print(output)

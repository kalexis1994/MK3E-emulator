"""Cross-check local startup, USB and SMALL reports without opening a device."""
import json
import re
from hashlib import sha256
import struct

if __package__:
    from . import stock_history as stock, ucx_report, keylab_status_report
else:
    import stock_history as stock
    import ucx_report
    import keylab_status_report

OUT = stock.OUT
FIXTURES = OUT.parent / "tests/fixtures"
CATALOG = OUT / "ghidra/catalog"


def load(path):
    return json.loads(path.read_bytes())


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def extent(release, catalog, reset):
    for report in (catalog, reset):
        check(report["version"] == release["version"] and
              report["zip_sha256"] == release["zip_sha256"], "Wrong release")
    entries = [r for r in catalog["entries"] if "product" in r]
    products = (588, 652, 716)
    check([r["product"] for r in entries] == list(products), "Missing model")
    check([r["product"] for r in reset["entries"]] == list(products), "Missing reset result")
    for image, run in zip(entries, reset["entries"], strict=True):
        count = run["ram_end"] - run["ram_start"]
        end = run["flash_source"] + count
        size = end - run["vtor"]
        member = image["end_exclusive"] - image["data"]
        check(0 < count == run["copied_bytes"] and end == run["end_exclusive"]
              and run["vtor"] == stock.START and run["flash_source"] >= stock.START
              and run["reset"] - stock.START == image["reset_file_offset"] - image["application"],
              "Inconsistent startup copy")
        check(size == run["extent_from_reset"] == release["application_bytes"]
              and member - size == run["prefix_from_reset"] == image["prefix_bytes_from_vectors"]
              == image["application"] - image["data"] == 64, "Extent mismatch")
    selected = reset["entries"][1]
    return {k: selected[k] for k in ("flash_source", "copied_bytes", "end_exclusive",
                                     "extent_from_reset", "prefix_from_reset")}


def captures(reference):
    ucx = OUT / "ucx-55cb5339e615"
    status = OUT / "status-ad3c5f55205b/events.jsonl"
    a = ucx_report.inspect(ucx)
    b = keylab_status_report.report(status)
    a["ghidra"] = ucx_report.compare_catalog(a, load(CATALOG / "1.2.1.json"))
    check(a == load(FIXTURES / "stock-ucx-1.2.1.json")
          and b == load(FIXTURES / "stock-status-1.2.1.json"), "Different captures")
    controls = [r for r in map(json.loads, (ucx / "headers.jsonl").read_bytes().splitlines())
                if r["event"] == "class" and r["direction"] == "in"]
    replies = [r for r in map(json.loads, status.read_bytes().splitlines())
               if r["event"] in ("GETSTATE", "GETSTATUS")]
    # Compare only types and lengths by ordinal. The captures are separate runs.
    timings = []
    for start, finish, reply in zip(controls[::2], controls[1::2], replies, strict=True):
        check(finish["usb_status"] == 0 and (finish["request"], finish["size"]) ==
              {"GETSTATE": (5, 1), "GETSTATUS": (3, 6)}[reply["event"]], "Order mismatch")
        if reply["event"] == "GETSTATUS":
            timings.append((finish["time"] - start["time"], reply["duration_us"]))
    delta = a["successful_nonempty_out_bytes"] - reference["extent_from_reset"]
    check(delta == reference["prefix_from_reset"], "USB length mismatch")
    return {"ordered_in_types_and_lengths_match": True, "in_count": len(replies),
            "ucx_out_bytes_minus_reset_extent": delta,
            "timing_columns": ["UCX", "USBPcap"],
            "first_getstatus_us": list(timings[0]),
            "max_later_getstatus_us": [max(col) for col in zip(*timings[1:])],
            "first_usbpcap_status": replies[1]["status"],
            "first_usbpcap_poll_ms": replies[1]["poll_ms"],
            "outbound_content_verified": False}


def small():
    folder = OUT / "private-usb"
    build = load(folder / "diagnostic-build.json")
    audit = load(folder / "package-audit.json")["native_guest"]
    rehearsal = load(folder / "rehearse-install.json")
    elf = (folder / "SMALL-diagnostic-lab.elf").read_bytes()
    check(sha256(elf).hexdigest() == build["elf_sha256"].lower()
          and build["payload_sha256"].lower() == audit["sha256"].lower()
          and audit["elf_load_check"]["exact_flat_match"], "Different diagnostic builds")
    ph = struct.unpack_from("<I", elf, 28)[0]
    stride, count = struct.unpack_from("<HH", elf, 42)
    segments = [struct.unpack_from("<8I", elf, ph + i * stride) for i in range(count)]
    loads = [r for r in segments if r[0] == 1 and r[4]]
    flat = bytearray()
    for _, offset, _, address, length, *_ in loads:
        check(address == stock.START + len(flat) and offset + length <= len(elf), "ELF load gap")
        flat.extend(elf[offset:offset+length])
    check(sha256(flat).hexdigest() == audit["sha256"].lower()
          and len(flat) == rehearsal["native_bytes"] == build["bytes"], "ELF mismatch")
    _, _, ram, source, copied, *_ = loads[-1]
    check(0x20000000 <= ram < 0x20024000 and ram + copied <= 0x20024000
          and source + copied == int(audit["elf_load_check"]["end_exclusive"], 16),
          "Expected final initialized RAM segment")
    return dict(flash_source=source, copied_bytes=copied, ram_start=ram, end_exclusive=source + copied,
                flat_bytes=len(flat), source="ELF program headers and emulator audit")


def header_observation(row, catalog):
    """Compare literal metadata only. Do not infer a field type from two bytes."""
    models = [r for r in catalog["entries"] if "product" in r]
    check(catalog["zip_sha256"] == row["zip_sha256"] and
          sorted(m["product"] for m in models) == [588, 652, 716], "Header references")
    selected, = (r for r in models if r["product"] == 652)
    pair = selected["header_0a_0b"]
    check(all(m["header_0a_0b"] == pair for m in models), "Model observations disagree")
    raw = bytes.fromhex(pair["bytes_hex"])
    check(len(raw) == 2 and int.from_bytes(raw, "little") == pair["as_u16_le"] ==
          int(row["opaque_0a"], 16), "Ghidra and ZIP header readings disagree")
    builds = set()
    for model in models:
        match = re.fullmatch(r"Kle3_fw_\d+__fw(\d+_\d+_\d+)_(\d+)__(\d{4}_\d{2}_\d{2})\.bin",
                             model["file"])
        check(match and match[1].replace("_", ".") == row["version"] and
              match[3] == row["date"], "Unexpected member metadata")
        builds.add(int(match[2]))
    check(len(builds) == 1, "Expected a common filename build")
    build = builds.pop()
    revision = int(selected["bcdDevice"], 16)
    return dict(**pair, byte_0a=raw[0], byte_0b=raw[1], build=build,
                bcdDevice=selected["bcdDevice"], model_count=len(models),
                equals_build_in_either_order=raw in (build.to_bytes(2, "little"), build.to_bytes(2, "big")),
                equals_bcdDevice_in_either_order=raw in (revision.to_bytes(2, "little"),
                                                       revision.to_bytes(2, "big")))


def inspect():
    releases = {}
    observations = {}
    for row in stock.history(OUT / "stock-history")["releases"]:
        v = row["version"]
        catalog = load(CATALOG / f"{v}.json")
        releases[v] = extent(row, catalog, load(CATALOG / f"{v}-reset.json"))
        observations[v] = header_observation(row, catalog)
    host = load(OUT / "ghidra/mcc-status.json")
    check(host["sha256"] == "dd28d192c9b057f8ff994f50512d852f76b45378317499de09e432d6033aaf8e",
          "Different MCC executable")
    ui = host["startup_observations"]
    manifest = {key: ui[key] for key in ("manifest_message_routine_key_references",
                "manifest_message_reachable_in_routine", "manifest_call_can_precede_dfu_init",
                "dfu_init_can_precede_manifest_call", "direct_calls_to_manifest_message_routine",
                "dispatch_message_attribution", "scope", "file_diagnostic_paths", "host_file_messages",
                "key_references_on_all_decoded_unknown_product_paths",
                "manifest_reference_on_all_decoded_init_paths")}
    return dict(stock=releases, mcc_static_manifest=manifest,
                header_0a_0b=dict(releases=observations, width="unknown", purpose="unknown",
                                  device_validation="unknown"),
                separate_official_installs=captures(releases["1.2.1"]),
                small_private=small(), bootloader_acceptance="unknown", erase_policy="unknown",
                physical_small_boot_verified=False, flash_ready=False)


if __name__ == "__main__":
    path = OUT / "ghidra/reset-evidence.json"
    path.write_text(json.dumps(inspect(), indent=2) + "\n", encoding="utf-8")
    print(path)

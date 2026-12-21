"""Sample one Windows hub port across a KeyLab restart. No MIDI, ETW or updater."""
import argparse
from datetime import datetime, timezone
import json
import struct
import time

if __package__:
    from . import usb_descriptors as usb
else:
    import usb_descriptors as usb


def reference(name):
    data = json.loads((usb.ROOT / "tests/fixtures" / name).read_bytes())
    return bytes(data["device"])


DEVICES = {
    reference("physical-usb.json"): "normal",
    reference("physical-update-usb.json"): "update",
    usb.PRIVATE_DEVICE: "private-test",
    usb.marker.DEVICE: usb.marker.STAGE,
}


def connection(info, port):
    # USB_NODE_CONNECTION_INFORMATION_EX. Only the classification is persisted.
    if len(info) < 35 or struct.unpack_from("<I", info)[0] != port:
        raise ValueError("Unexpected port response")
    status, = struct.unpack_from("<I", info, 31)
    if status != 1:
        return ("disconnected" if status == 0 else f"port_status_{status}", None)
    address, = struct.unpack_from("<H", info, 25)
    return DEVICES.get(info[4:22], "unrecognized"), address


def verify_marker(row, address):
    selected = dict(row, id=usb.PRIVATE_ID)
    result = usb.capture(selected, usb.marker.STAGE, include_address=True)
    if address != result["address"]:
        raise ValueError("USB address changed during entry probe")
    return usb.marker.witness(result)


def verify(row, stage):
    selected = dict(row, id=usb.PRIVATE_ID if stage == "private-test" else usb.STOCK_ID)
    result = usb.capture(selected, stage, include_address=True)
    try:
        usb.validate(stage, result)
    except SystemExit as error:
        raise ValueError("Unexpected descriptor contents") from error
    return result["address"], len(result["configuration"])


def watch(row, query, emit, seconds, stop):
    port = row["port"]
    request = struct.pack("<I", port)
    start = previous = time.monotonic()
    last = None
    confirmed = False
    retry = 0
    samples = port_errors = verification_errors = 0
    max_gap = 0.0
    while time.monotonic() - start < seconds and not stop.exists():
        try:
            key = connection(query(usb.GET_CONNECTION, request, 4096), port)
        except OSError as error:
            key = ("unavailable", None)
            port_errors += 1
            reason = f"win32_{error.winerror}"
        except ValueError:
            key = ("unavailable", None)
            port_errors += 1
            reason = "invalid_port_response"
        now = time.monotonic()
        max_gap = max(max_gap, now - previous)
        previous = now
        samples += 1
        stage, address = key
        if key != last:
            emit("transition", stage=stage, **({"reason": reason} if stage == "unavailable" else {}))
            last, confirmed, retry = key, False, now
        if not confirmed and stage in DEVICES.values() and now >= retry:
            retry = now + 0.25
            try:
                fields = {}
                if stage == usb.marker.STAGE:
                    fields["entry"] = verify_marker(row, address)
                    length = len(usb.marker.CONFIGURATION)
                else:
                    actual, length = verify(row, stage)
                    if address != actual:
                        raise ValueError("USB address changed during verification")
            except (OSError, ValueError):
                verification_errors += 1
            else:
                confirmed = True
                emit("verified", stage=stage, configuration_bytes=length, **fields)
        time.sleep(0.02)
    emit("stopped", samples=samples, unavailable_samples=port_errors,
         verification_errors=verification_errors, max_gap_ms=round(max_gap*1000, 2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=180)
    args = parser.parse_args()
    if not 1 <= args.seconds <= 600:
        parser.error("Choose 1 to 600 seconds")
    matches = [row for row in usb.targets() if row["id"] == usb.STOCK_ID]
    if len(matches) != 1:
        raise SystemExit("Connect exactly one KeyLab Essential 61 mk3 in normal mode")
    row = matches[0]
    verify(row, "normal")
    folder = usb.OUT / ("boot-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ"))
    folder.mkdir(parents=True)
    print(folder.name, flush=True)
    with usb.hub_reader(row) as query, (folder / "events.jsonl").open("x", encoding="ascii") as log:
        origin = time.monotonic()

        def emit(event, **fields):
            record = dict(event=event, ms=round((time.monotonic() - origin)*1000, 2), **fields)
            print(json.dumps(record), file=log, flush=True)
            print(record, flush=True)

        watch(row, query, emit, args.seconds, folder / "stop")


if __name__ == "__main__":
    main()

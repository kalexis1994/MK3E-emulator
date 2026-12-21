"""Read a device-filtered USBPcap 1.5 stream. No USB writes or raw capture files.

Call only after checking the KeyLab update descriptors on the selected port.
The capture source must be restricted to its current USB address with a
36-byte snapshot limit by default. Opt-in download comparison reads 64 more
bytes in memory and passes only the original prefix to other observers.
The live reader requires a verified update device
and a matching public state response or language descriptor. The stdin
reader requires a language descriptor. Public-read mode separately recognizes
the three public label prefixes on an already verified Update port. It never
uses these to calibrate DFU transactions. No IRP identifiers are persisted.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import struct
import subprocess
import sys
import threading
import time

GLOBAL = struct.Struct("<IHHIIII")
PACKET = struct.Struct("<IIII")
CONTROL = struct.Struct("<HQIHBHHBBIB")
SETUP = struct.Struct("<BBHHH")
SNAP = CONTROL.size + SETUP.size
USBPCAP = 249


def snapshot_size(comparison):
    return SNAP if comparison is None else SNAP + 64


def observe_download_control(comparison, packet, wirelen, bus, device):
    """The only consumer of the extended snapshot. Address filtering also applies here."""
    if len(packet) < CONTROL.size:
        # A non-control URB can have a 27-byte base header and no data.
        if len(packet) == 27 and packet[22] != 2:
            return
        comparison.invalidate("short_header")
        return
    hdr, token, status, _, info, root, address, ep, kind, size, stage = CONTROL.unpack_from(packet)
    if (root, address) != (bus, device):
        raise ValueError("Unexpected USB address. Check the device filter")
    if kind != 2 or ep & 127:
        return
    if hdr != CONTROL.size or wirelen != hdr + size:
        comparison.invalidate("invalid_control_extent")
    elif (stage, info) == (0, 0) and len(packet) >= SNAP:
        # USBPcap only defines the status field on completion.
        comparison.observe_setup(token, SETUP.unpack_from(packet, hdr), packet[SNAP:],
                                 len(packet) == wirelen)
    elif (stage, info) == (3, 1):
        comparison.observe_completion(token, status == 0 and size == 0)
    else:
        comparison.invalidate("invalid_control_stage")


def decode_reply(event, payload):
    """Decode just the public status fields, also used to check saved traces."""
    if event == "GETSTATE" and len(payload) == 1:
        return {"state": payload[0]}
    if event == "GETSTATUS" and len(payload) == 6:
        return {"state": payload[4], "status": payload[0],
                "poll_ms": int.from_bytes(payload[1:4], "little"), "string_index": payload[5]}
    raise ValueError("Unexpected response type or length")


def read_exact(stream, count):
    data = stream.read(count)
    if len(data) != count:
        raise ValueError("Truncated USBPcap input")
    return data


def replies(stream, bus, device, *, midi_probe=False, verified_update=False, metrics=None, public_reads=False,
            origin_us=None, activity=None, upload_probe=False, comparison=None):
    if not (1 <= bus <= 65535 and 1 <= device <= 127):
        raise ValueError("Invalid USB address")
    magic, major, minor, _, _, snap, link = GLOBAL.unpack(read_exact(stream, GLOBAL.size))
    limit = snapshot_size(comparison)
    if (magic, major, minor, snap, link) != (0xa1b2c3d4, 2, 4, limit, USBPCAP):
        raise ValueError(f"Expected a {limit}-byte USBPcap stream")
    active = {}
    descriptors = {}
    matched_labels = set()
    labels = {0x301: "Arturia", 0x302: "Keylab Essential 3 DFU", 0x306: "MCU Flash"}
    optional_strings = {0x304, 0x305}
    calibrated = False
    initial = origin_us
    while head := stream.read(PACKET.size):
        if len(head) != PACKET.size:
            raise ValueError("Short record header")
        sec, usec, caplen, wirelen = PACKET.unpack(head)
        if not 0 < caplen <= min(limit, wirelen) or usec >= 1_000_000:
            raise ValueError("Invalid packet extent")
        packet = read_exact(stream, caplen)
        if comparison is not None:
            observe_download_control(comparison, packet, wirelen, bus, device)
            packet = packet[:SNAP]
            caplen = len(packet)
        if activity is not None:
            if origin_us is None:
                raise ValueError("Activity window requires the shared clock")
            activity.observe_frame(sec * 1_000_000 + usec - origin_us, packet, bus, device)
        if len(packet) < CONTROL.size:
            continue
        hdr, token, status, _, info, root, address, ep, kind, size, stage = CONTROL.unpack_from(packet)
        if (root, address) != (bus, device):
            raise ValueError("Unexpected USB address. Check the device filter")
        if metrics is not None:
            metrics["frames"] += 1
        if (midi_probe and hdr == 27 and kind == 3 and ep == 0x81 and info == 1
                and status == 0 and packet[hdr:hdr+8] == bytes.fromhex("04 f0 7e 7f 04 06 02 00")):
            yield {"event": "calibrated", "source": "MIDI identity reply"}
            return
        if hdr != CONTROL.size or kind != 2 or ep & 127:
            continue
        now = sec * 1_000_000 + usec
        if initial is None:
            initial = now
        if stage == 0 and info == 0:
            # Only the optional download observer above sees bytes beyond SETUP.
            if token in active or token in descriptors:
                raise ValueError("Ambiguous pending request")
            if size != SETUP.size or caplen != SNAP:
                continue
            bm, req, value, index, length = SETUP.unpack_from(packet, hdr)
            if public_reads and bm == 128 and req == 6 and (
                (value in (0x100, 0x200) and index == 0)
                or ((value in labels or value in optional_strings) and index == 0x409)
            ):
                if len(descriptors) >= 32:
                    raise ValueError("Too many pending descriptor requests")
                descriptors[token] = (now, value, length)
                continue
            if (bm, req, value, index) == (128, 6, 0x300, 0) and length >= 4:
                expected = 4
            elif upload_probe and (bm, req, value, index, length) == (161, 2, 0, 0, 64):
                if not verified_update or not calibrated:
                    raise ValueError("Unexpected upload before Update calibration")
                expected = length
            elif (bm, value, index) == (161, 0, 0) and (req, length) in ((3, 6), (5, 1)):
                expected = length
            else:
                continue
            if len(active) >= 32:
                raise ValueError("Too many unanswered status requests")
            active[token] = (now, req, expected)
        elif stage == 3 and info == 1 and token in descriptors:
            sent, value, requested = descriptors.pop(token)
            if value in optional_strings and status and now >= sent:
                # A rejected optional string is a result, never a calibration.
                yield dict(event="descriptor_error", value=value, requested=requested,
                           usb_status=f"0x{status:08x}", time_us=now-initial, duration_us=now-sent)
                continue
            if now < sent or status or size > requested or wirelen != hdr + size:
                raise ValueError("Incomplete public descriptor request")
            if value in optional_strings:
                if size < 2 or size > 254 or size % 2 or packet[hdr:hdr+2] != bytes((size, 3)):
                    raise ValueError("Invalid optional string response")
            if value in labels and verified_update:
                text = labels[value].encode("utf-16-le")
                expected_prefix = bytes((len(text) + 2, 3)) + text[:6]
                if size != len(text) + 2 or packet[hdr:] != expected_prefix:
                    raise ValueError("Unexpected public label length or prefix")
                matched_labels.add(value)
            # Responses are truncated by the capture filter. Log only lengths.
            yield dict(event="descriptor", value=value, requested=requested, returned=size,
                       time_us=now-initial, duration_us=now-sent)
        elif stage == 3 and info == 1 and token in active:
            sent, req, expected = active.pop(token)
            if req == 2:
                # The trace records transport evidence only. A short packet can end an upload.
                if now < sent or size > expected or wirelen != hdr + size or caplen != min(wirelen, SNAP):
                    raise ValueError("Bad upload completion length")
                yield dict(event="DFU_UPLOAD", block=0, requested=expected, returned=size,
                           usb_status=f"0x{status:08x}", time_us=now-initial, duration_us=now-sent)
                continue
            if now < sent or status or size != expected or caplen != hdr + size or wirelen != caplen:
                raise ValueError("Incomplete or failed USB response")
            payload = packet[hdr:]
            if req == 6:
                if payload[:2] != b"\x04\x03":
                    raise ValueError("Invalid language-list response")
                calibrated = True
                if origin_us is None:
                    yield {"event": "calibrated", "time_us": now - initial}
                else:
                    yield dict(event="language", time_us=now-initial, duration_us=now-sent)
            else:
                if not calibrated and verified_update and req == 5 and payload[0] <= 10:
                    calibrated = True
                    yield {"event": "calibrated", "source": "DFU state on verified update port"}
                if not calibrated:
                    raise ValueError("Status received before calibration")
                event = "GETSTATUS" if req == 3 else "GETSTATE"
                if comparison is not None:
                    comparison.observe_reply(event, payload)
                if activity is not None and event == "GETSTATUS":
                    activity.observe_status(now - initial, payload)
                yield {"event": event,
                       "time_us": now - initial, "duration_us": now - sent,
                       "reply_hex": payload.hex(), **decode_reply(event, payload)}
    if active or descriptors:
        raise ValueError("Capture ended with a pending status request")
    if public_reads:
        if not verified_update or matched_labels != labels.keys():
            raise ValueError("Missing verified public labels")
        yield dict(event="labels_checked", count=len(matched_labels))
    elif not calibrated:
        raise ValueError("No calibration response")


def listen(bus, device, tag, calibration, public_reads=False, *, origin_us=None, activity=None, upload_probe=False,
           comparison=None):
    """Run a single bounded device-filtered session with the installed Windows tool."""
    if sys.platform != "win32" or not sys.flags.isolated or not sys.flags.no_site:
        raise RuntimeError("Run with Windows python -I -S")
    if not re.fullmatch("[a-f0-9]{12}", tag) or not (1 <= bus <= 65535 and 1 <= device <= 127):
        raise ValueError("Check session name and USB address")
    if comparison is not None and (calibration or public_reads or upload_probe):
        raise ValueError("Download comparison requires a dedicated Update capture")
    exe = Path(r"C:\Program Files\USBPcap\USBPcapCMD.exe")
    if sha256(exe.read_bytes()).hexdigest() != "8b13173e9453fda9914d707c732880de44081e20e1113b3a2c827abd7a28b15d":
        raise ValueError("Expected the verified local USBPcapCMD 1.5.4.0")
    folder = Path(__file__).resolve().parents[1] / "out" / ("status-" + tag)
    folder.mkdir(exist_ok=False)
    limit = 60 if calibration else (180 if public_reads or upload_probe else 600)
    finished = threading.Event()
    with (folder / "events.jsonl").open("x", encoding="ascii", buffering=1) as log:
        def write(event):
            log.write(json.dumps(event, separators=(",", ":")) + "\n")
        write(dict(event="starting", limit_seconds=limit, calibration_only=calibration))
        if public_reads:
            write(dict(event="public_reads"))
        command = [str(exe), "-d", rf"\\.\USBPcap{bus}", "--devices", str(device),
                   "-s", str(snapshot_size(comparison)), "-o", "-"]
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, cwd=exe.parent,
                              creationflags=subprocess.CREATE_NO_WINDOW) as proc:
            def guard():
                until = time.monotonic() + limit
                while not finished.wait(.25):
                    if time.monotonic() >= until or (folder / "stop").exists():
                        break
                if proc.poll() is None:
                    proc.terminate()
            watcher = threading.Thread(target=guard, daemon=True)
            watcher.start()
            count = 0
            metrics = {"frames": 0}
            try:
                write(dict(event="listening"))
                for event in replies(proc.stdout, bus, device, midi_probe=calibration,
                                     verified_update=not calibration, metrics=metrics,
                                     public_reads=public_reads, origin_us=origin_us, activity=activity,
                                     upload_probe=upload_probe, comparison=comparison):
                    if calibration and event["event"] != "calibrated":
                        raise ValueError("Unexpected status during calibration")
                    write(event)
                    if calibration:
                        break
                    count += event["event"] not in ("calibrated", "labels_checked")
            except (OSError, ValueError) as exc:
                if comparison is not None:
                    comparison.invalidate("capture_error")
                write(dict(event="error", detail=str(exc)))
            finally:
                finished.set()
                watcher.join(3)
                if activity is not None:
                    metrics["activity"] = activity.result
                if comparison is not None:
                    metrics["download_comparison"] = comparison.result()
                write(dict(event="stopped", replies=count, **metrics))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bus", type=int, required=True)
    parser.add_argument("--device", type=int, required=True)
    parser.add_argument("--session", help="Local capture session tag, otherwise read stdin")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--calibrate", action="store_true")
    mode.add_argument("--public-reads", action="store_true")
    mode.add_argument("--upload-probe", action="store_true", help="Record first upload length and USB status only")
    args = parser.parse_args()
    if args.session:
        listen(args.bus, args.device, args.session, args.calibrate, args.public_reads,
               upload_probe=args.upload_probe)
        raise SystemExit(0)
    if args.calibrate or args.public_reads or args.upload_probe:
        parser.error("Live capture requires --session")
    for event in replies(sys.stdin.buffer, args.bus, args.device):
        print(json.dumps(event), flush=True)

# Read-only DFU state queries on Windows

[The reader](../tools/dfu_idle_reader.py) targets a single KeyLab Essential 61 mk3 in the verified 27-byte Update configuration. It uses the installed Arturia USB MIDI driver and its x64 API. MCC must be closed and there must be no other updater or active transfer. The program checks the DLL and driver hashes, API version, device count, driver mode and configuration. It checks the USB address and hub profile again after closing the handle. No driver replacement, administrator rights for the reader, or firmware file is required.

## Requests

| Command | First request | Conditional follow-up |
| --- | --- | --- |
| `python tools/dfu_idle_reader.py` | GETSTATE | None |
| `python tools/dfu_idle_reader.py --idle-status` | GETSTATE | GETSTATUS only in dfuIDLE, then GETSTATE only if still idle with status and timeout zero |

The [USB DFU 1.1 request table](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=10) defines GETSTATE as an interface class IN transfer with request 5 and a one-byte response. GETSTATUS uses request 3 and six response bytes. Both requests use interface zero and value zero here. Their setup bytes are `A1 05 00 00 00 00 01 00` and `A1 03 00 00 00 00 06 00`. GETSTATUS participates in state transitions during an update. Never poll it alongside MCC. GETSTATE cannot report whether a previous application ran.

The driver's public input function takes separate recipient and class selectors. The locally installed x64 pair maps the two selectors used by the reader to the Windows [class interface request](https://github.com/microsoft/win32metadata/blob/main/generation/WinSDK/RecompiledIdlHeaders/shared/usb.h#L145). This mapping is specific to the pinned binaries. The reader has no command-line parameter for arbitrary request codes, memory addresses, transfer lengths, payloads or device writes. It never clears an error, resets the device or retries a failed request.

## Physical result with the restored official application

The [record](../tests/fixtures/dfu-idle-reads.json) comes from a manual Update boot after successful RF 08 recovery. MCC was closed. These four operations were independently matched by request type, request code, value, interface, length and response. The status capture retained only the selected fields and timing. Both API runs saw a stable Update profile. The observer stopped with exactly four replies and eight frames.

| Run | Request | Response | Duration |
| --- | --- | --- | ---: |
| Default | GETSTATE | 02 | 1.838 ms |
| Conditional | GETSTATE | 02 | 1.618 ms |
| Conditional | GETSTATUS | 00 00 00 00 02 00 | 2.942 ms |
| Conditional | GETSTATE | 02 | 2.958 ms |

The returned state remained dfuIDLE. Status, poll timeout and string index were zero. This is the first independent idle GETSTATUS baseline in this lab. The earlier MCC captures sampled GETSTATUS during transfers. None of the four reads returned application memory or boot history. No firmware file was loaded. No driver was changed.

## Independent validation

The [offline checker](../tools/dfu_idle_evidence.py) takes a folder with the API output of the default and conditional runs in `state.json` and `idle.json` plus `events.jsonl` from the existing USBPcap status monitor. For this test start the monitor only after verifying the current USB address and bus. Validate the first GETSTATE against the monitor before the conditional run. Stop the monitor after the second run. The checker requires two stable profiles, four ordered replies, identical decoded fields, positive durations, exactly eight USB frames and a clean stop. A different state is diagnostic information but fails this idle calibration. The capture observer needs elevated privileges on this PC. The reader runs separately.

Run `python -m unittest tools.test_dfu_idle_reader tools.test_keylab_status` for offline checks.

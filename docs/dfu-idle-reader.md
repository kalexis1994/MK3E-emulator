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

## First observed state after a manual Update restart

The owner powered the KeyLab off and back into Update on the same port with MCC closed and official 1.2.1 installed. The [reader](../tools/dfu_boot_reader.py) first recorded a steady baseline, then ran the same sampling schedule on the new connection. It issued GETSTATE at offsets of 0, 50, 250, 1000 and 3000 ms from the start of sampling. The final idle sample included GETSTATUS and a confirming GETSTATE. The [portable evidence](../tests/fixtures/dfu-boot-reads.json) contains the two API records, paired trace fingerprints and relative USB timing. Only the restart run was captured by USBPcap.

| Observation | Time from USB connection | Time from verified Update profile |
| --- | ---: | ---: |
| USBHUB3 profile | 316.923 ms | 0 ms |
| Language descriptor reply | 324.249 ms | 7.326 ms |
| First GETSTATE request | 397.936 ms | 81.013 ms |
| First GETSTATE reply | 400.179 ms | 83.256 ms |
| Last GETSTATE reply | 3406.175 ms | 3089.252 ms |

The first transaction took 2.243 ms. The two observers used one time origin. The watchdog measured up to 84 µs of clock deviation and ETW reported zero lost events. The language reply was separate from the seven DFU replies. All six state reads returned 02 and the status read returned 00 00 00 00 02 00. Every captured DFU response agreed with the driver and with the steady baseline.

The connection event comes from the host hub. It is later than power-on. Sensor timing includes Windows enumeration, driver availability and reader checks. A single observation cannot establish the earliest possible response or exclude transient states before or between samples. The manual restart is a reference for future observations. No firmware was installed and there was no new custom boot attempt.

Run `python tools/dfu_boot_reader.py` for an already idle Update device. The optional `--after-restart` waits up to 150 seconds for one manual restart on the same port. The reader checks the Update profile, stops on address changes and ends sampling on a nonidle state. A hub outage by itself cannot verify a restart. The [paired report](../tools/dfu_boot_report.py) requires independent USBHUB3 evidence of a disconnect, reconnect and Update profile. Use `python tools/dfu_boot_report.py out/paired-c176ba9087c5` on this PC, or `python -m unittest tools.test_dfu_boot_reader` for portable tests.

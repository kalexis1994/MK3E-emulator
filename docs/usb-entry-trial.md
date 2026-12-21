# RF 05 USB entry experiment

The later [Windows history and reset comparison](usb-boot-history.md) checks removal records, OS descriptor caching and counter behavior across guest restarts.

## Repeat with failed enumeration monitoring

The operator installed the same RF05 archive once from manual Update. MCC showed an error and the keyboard remained in Update. The operator restored official 1.2.1. USBHUB3 confirmed normal enumeration and the independent hub observer verified the 215-byte normal configuration. All three observers stopped. The archived guest, experimental package and both official recovery copies passed local digest checks before the test. The traffic monitor excluded the firmware data.

| Observation | RF05 repeat | Official recovery |
| --- | ---: | ---: |
| DFU busy / idle pairs | 89 | 3,023 |
| Final GETSTATUS | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| Completed application-mode request | 499.951 ms | 499.391 ms |
| Port detached | 104.498 ms | 125.215 ms |
| First returning profile | Update | Normal |
| Control transactions after profile | 11 | 21 |

Each transfer produced one successful USB enumeration. No intermediate profile or matched failed-enumeration identity appeared. The two USBHUB3 sessions reported zero lost events. The hub observer recorded 22,127 samples across both transfers, with a maximum sampling gap of 32 ms. The three expected Kernel-PnP removals matched, the shared lab ID had no removal and the RF05 revision cache key remained absent.

Both sequences matched their [manual controls](boot-enumeration.md) in request categories, order, lengths and completion codes. The second request in each was a Device Qualifier STALL. This time the request was recorded directly. No RF05 live marker appeared. The difference of 20.717 ms between detached intervals cannot establish where execution stopped. A reset before a visible response and rejection before entry remain compatible. There is no reason to repeat this installation with the same observers.

The [portable record](../tests/fixtures/usb-entry-repeat.json) preserves the comparison. Run `python -m unittest tools.test_usb_entry_repeat` for offline checks. On the capture PC, `python tools/usb_entry_repeat.py` verifies the private logs. The optional `--windows-history` reads the current cache and retained removal events. It never opens the keyboard.

This trial asks whether the independent reset handler can answer the PC after the updater finishes. It has no LCD, pad, MIDI, storage or update service. A control endpoint is the only application output. Recovery depends on the original loader remaining available.

## Entry and recognition

[The reset code](../usb-entry-probe/src/reset.s) samples PRIMASK before masking interrupts, reads CONTROL and IPSR, establishes the stack and passes the three observations into Rust. The application uses stack-local state and constants in flash. It skips the previous VTOR write, RAM copy, clock tree switch and interrupt dispatch. The USB clock, peripheral, transceiver and control endpoint must still work to provide a positive signal.

The [private test ID 1209:0001](https://pid.codes/1209/0001/) is shared and restricted to in-house use. Never distribute devices using this ID. The same-port observer checks the exact device and configuration, manufacturer and product, then requests configuration string 3 twice. The [recognizer](../tools/usb_entry_marker.py) requires a stable address and matching register fields with consecutive 16-bit counts. A repeated cached answer fails this check.

An example pair is `RF05-01-02-00-0001` followed by `RF05-01-02-00-0002`. The fields are PRIMASK, CONTROL, IPSR and the read count in hexadecimal. They describe application entry and the lifetime of the current guest, independent of USB resets. No USB serial string is requested.

A verified pair would provide evidence of executing the RF 05 handler through a live control transfer. It cannot reconstruct the precise branch instruction inside the loader. A static descriptor, the shared ID, a final DFU status or the absence of replies is insufficient to decide whether the processor ever reached reset.

## Offline rehearsal

Run `./build.ps1 run --locked -- usb-entry` to generate `out/usb-entry.json`. The ARM guest starts directly at its reset vector. Eight runs vary RAM fill, inherited USB state, stack selection and interrupt mask. A host reset occurs after a short descriptor read. The host then checks address assignment, descriptors, configuration, an unsupported string, two marker reads and a third after another bus reset. A separate missing-clock case keeps the pull-up off. All register and timing assumptions remain model-dependent.

The private 5,608-byte application ends at 0x08008DE8 exclusive. Its SHA-256 is `8d0e46ad6856b91e64290aa952d9a9279e47544c4f3e6a91161aa09485283697`. The archived 6,230-byte package in `out/usb-entry-005` has SHA-256 `9f495a86ae6be4c738848d57a2582941d93fd0cc9c7054f2b6f7cad0e2623516`.

## Physical result

**Entry remains unconfirmed. Do not reinstall RF 05.** The owner reported an MCC error after the transfer. The hub saw no RF 05 candidate descriptor. It verified the 27-byte MCU Flash profile at 85.000 seconds. After the owner turned the unit off and back on without pressing any buttons, the same profile returned at 137.031 seconds. The owner confirmed that the keyboard still displayed update mode.

| Observation | RF 05 attempt | Official 1.2.1 recovery |
| --- | ---: | ---: |
| Total DFU replies | 180 | 6,048 |
| GETSTATUS replies with status 0 | 179 | 6,047 |
| Leading pairs of states 4 and 5 | 89 | 3,023 |
| First and longest GETSTATUS | 89,984 µs | 2,113,982 µs |
| Last GETSTATUS | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| Verified USB configuration after transfer | MCU Flash, 27 bytes | Normal MIDI, 215 bytes |

The 89 observed pairs are consistent with 5,608 application bytes plus the 64-byte member header divided into at most 64 bytes per block. The observer excluded outbound content. It cannot establish what was written or what the loader accepted. The independent hub log sampled the same port 10,792 times with a maximum gap of 93 ms and no verification errors. A short-lived event could have escaped observation. The operator coordinated the two sessions with the continuous hub monitor. Their timestamps use separate origins.

A normal power cycle also returned to update mode, so the failure persisted beyond MCC's immediate reconnect. A loader rejection, early reset or failure before USB enumeration remain possible. A missing marker alone cannot distinguish them. Another host capture of the same terminal status would not resolve this. Seek a vendor-supported boot decision log or a trace at application reset before planning another write.

The official profile was verified at 218.093 seconds. Windows reported MIDI, DINTHRU, MCU/HUI and ALV as OK. The owner confirmed recovery. All captures stopped. [The local replay](../tools/usb_entry_evidence.py) checks the preserved archive and logs. [The portable record](../tests/fixtures/usb-entry-trial.json) includes anonymized hub events and the DFU summaries.

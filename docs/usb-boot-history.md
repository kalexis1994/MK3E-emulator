# Windows traces of an interrupted KeyLab boot

The PC retained evidence of the expected KeyLab removals. It retained no positive RF05 identity in the sources examined. A loader returning directly to Update and an application interrupted before its first identifying USB response are still indistinguishable here.

## Independent removal records

[The history reader](../tools/usb_boot_history.py) pins six hub recordings and three paired USBHUB3 sessions by their existing fixture digests. The first six windows use the UTC directory name created just before hub polling. The remaining three use the local clock origin saved by the paired monitor, ending at profile detection. [The Windows reader](../tools/read_usb_removals.ps1) selects Kernel-PnP Device Management event 1010 in each interval. The local provider describes a device reported missing from the bus. The reader keeps relative offsets and counts for two USB product families only.

All 21 expected removals matched in order. Maximum absolute disagreement was 25.928 ms for the polling sessions and 0.493 ms for the three paired sessions. The 100 ms alignment tolerance is a consistency check for separate observers. It has no relationship to the duration of guest execution.

| Session | Matched removals | Profiles removed, in order |
| --- | ---: | --- |
| RF03 | 3 | Normal, Update, Update |
| Official hub reference | 2 | Normal, Update |
| RF04 | 3 | Normal, Update, Update |
| RF05 | 4 | Normal, Update, Update, Update |
| Manual calibration | 3 | Normal, Normal, Update |
| RF07 | 3 | Normal, Update, Update |
| Official transfer, logo trial, recovery | 3 | Update in each window |

The event's DeviceCount was 11 for all seven removals from normal mode and 1 for all fourteen from Update. The **previous** profile comes from the independent port recording. Counts are specific to this PC and cannot determine the next boot. The logo attempt and recovery each removed the same Update profile despite their different outcomes.

For RF05 the last three removals occurred at the experimental transfer, a button-free restart and the official recovery. There was no additional removal of the shared lab ID. A device that disappears before Windows creates a device instance may leave no removal record. The event log need not retain every historical observation and the ID alone cannot identify a physical unit.

## Revision-specific cache

Windows indexes [USB registry entries](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/usb-device-specific-registry-settings) by the vendor, product and revision fields in the device descriptor. The [OS descriptor query](https://learn.microsoft.com/en-us/windows-hardware/drivers/usbcon/microsoft-defined-usb-descriptors) uses string index 0xEE. We read three keys without modifying them.

| Descriptor | Revision key | Snapshot |
| --- | --- | --- |
| Normal | `1C75028C1201` | osvc 0000 |
| Update | `1C75028C0200` | osvc 0000 |
| RF05 | `120900010005` | Key absent |

The two zero values indicate no valid OS string response. The cache has no trial or port binding and could be cleared. A missing key cannot exclude a transient descriptor response. The RF05 ID is shared for lab use. A matching key would warrant further correlation only.

## What could distinguish two executions?

The [reset comparison](../src/emulation/native_lcd/usb_entry_probe/reset_comparison.rs) executes the RF05 ARM binary in Unicorn. The archived payload digest matched. The virtual host sends the three [manual enumeration](boot-enumeration.md) request types and lengths, then an additional synthetic OS string query. Both unsupported requests stall. The next SETUP succeeds each time. The host reads the live configuration string twice in each scenario.

| Guest state | Counter pair |
| --- | --- |
| First run | 1, 2 |
| Same guest after a USB bus reset | 3, 4 |
| Fresh guest from its reset vector | 1, 2 |

The comparison holds the starting register choices constant. It simulates fresh application entry, without modeling the hardware reset source. Actual live pairs from the same device would establish that the handler ran. Interpreting a counter restart would require accounting for other readers, 16-bit wrap, cached replies and reinitialization. A restart of application state alone does not identify a CPU reset. The historical [RF05 trial](usb-entry-trial.md) never yielded either pair.

## Failed enumeration before a profile

The [port observer](../tools/keylab_port_edges.py) now subscribes to USBHUB3 event 197. Its version 0 template on this x64 host contains a device handle, vendor, product, revision and port. During an enumeration, the observer requires a matching handle from a failed event 61 on the bound hub and port. Either event may arrive first. Connection changes and new attempts discard stale candidates. A matched identity is a clue only. The observer saves no handles, raw descriptors or serial numbers. Standard successful-cycle reports continue to reject failed enumerations.

This branch has synthetic coverage only. The original monitors excluded event 197. A failure can lack a usable identity or matching handle. Seeing Update after an unidentified interval still leaves both early paths open. A loader decision tied to this image or a live application response before the return would supply different evidence.

## Reproduce

```powershell
./build.ps1 run --locked -- usb-entry --output out/boot-evidence
./build.ps1 test --locked --test usb_entry
python -m unittest -q tools.test_usb_boot_history tools.test_usb_entry_marker tools.test_port_edges
```

The [portable snapshot](../tests/fixtures/usb-boot-history.json) has no absolute times or instance paths. On the original PC, `python tools/usb_boot_history.py` reads the local history and the saved recordings again. Missing or extra KeyLab events invalidate the alignment and require inspection. These commands never install firmware or issue a USB request to the keyboard.

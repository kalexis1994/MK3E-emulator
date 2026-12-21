# KeyLab Essential 61 mk3 in Update mode

The [STM32G0 comparison](stm32g0-dfu-comparison.md) distinguishes the system-memory bootloader, two CubeG0 examples and the observed Arturia transition.

## Direct observation with MCC closed

Two independent calls to `python tools/driver_readback.py update` agreed on the [public profile](../tests/fixtures/dfu-public-reads.json). The reader checks the hub before and after opening the installed Arturia driver. The x64 DLL is pinned to the locally tested binary and API 5.13. Both calls saw driver mode 1, a matching 27-byte configuration and the same three strings. No update operation was started. The serial string was excluded.

USBPcap recorded six completed control transfers (12 frames) at the verified Update address. Each used standard GET_DESCRIPTOR, language 0x0409 and a requested length of 256 bytes.

| String index | Full string from hub and driver | Response bytes | First round (µs) | Second round (µs) |
| --- | --- | ---: | ---: | ---: |
| 1 | Arturia | 16 | 1952 | 1145 |
| 2 | Keylab Essential 3 DFU | 46 | 2967 | 2963 |
| 6 | MCU Flash | 20 | 2966 | 2966 |

The 36-byte snapshot includes only eight response bytes after the USBPcap header. The parser checks the length, type and first three UTF-16 characters. Full string equality is checked separately through the APIs. The address filter did not show separate hub reads or DFU state traffic. The hub returned the language list. An earlier call to the driver string getter with index 0 returned 0xee000047 without a corresponding transfer in that capture. The first monitor run failed its language calibration and was excluded. The repeated run used separate public-label validation in `keylab_status.py --public-reads`. A normal status capture still requires its own calibration.

`TUSBAUDIO_GetDfuStatus` returned four zeros in a fresh process before opening the device. These are local updater fields. They provide no evidence of device state. No standalone DFU class requests were issued in this experiment.

## What the keyboard advertises

The [Update profile](../tests/fixtures/physical-update-usb.json) has one interface, number 0, alternate 0, class/subclass/protocol FE/01/02 and no additional endpoints. The DFU functional descriptor reports 0x011A, a 255 ms detach timeout and 64-byte transfers. Per the [DFU functional descriptor](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=13), attributes 0x0B advertise download, upload and self-detach with manifestation tolerance clear. The [normal profile](../tests/fixtures/physical-usb.json) has the same attributes but revision 0x0110 and a 215-byte configuration. The interface label supplies no memory map. The subsequent [first upload test](dfu-upload-probe.md) returned a USB STALL and no file data. Readable regions and extension support remain unknown.

## Status replies observed during previous MCC transfers

The [RF 07 and recovery record](../tests/fixtures/port-pulse-trial.json) shows these response bytes, interpreted using the [DFU state definitions](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=22).

| Request | Reply in hex | Meaning | RF 07 count | Official recovery count |
| --- | --- | --- | ---: | ---: |
| GETSTATE | 02 | dfuIDLE | 1 | 1 |
| GETSTATUS | 00 00 00 00 04 00 | dfuDNBUSY | 14 | 3023 |
| GETSTATUS | 00 00 00 00 05 00 | dfuDNLOAD-IDLE | 14 | 3023 |
| GETSTATUS | 00 01 00 00 07 00 | dfuMANIFEST, poll after 1 ms | 1 | 1 |

Both end with status zero in state 7. The next observed USB profiles diverge. RF 07 returned to MCU Flash and recovery returned to normal operation. There is no captured completion result after state 7 and no physical application-entry marker.

The [post-transfer study](after-manifestation.md) recovers the language descriptors omitted by the DFU summary and compares them with passive boots.

## Timing across twelve historical captures

Run `python tools/dfu_timing.py` offline. The first GETSTATUS duration is the measured request-to-reply interval, distinct from the poll timeout encoded in the reply. Seven official captures include five paired recoveries. RF 03 has no comparable trace and RF 06 was offline only.

| Application | Bytes | Rounded 2 KiB units | First GETSTATUS (ms) |
| --- | ---: | ---: | ---: |
| 0.0.1 | 12052 | 6 | 157.776 |
| 0.0.2 | 12068 | 6 | 157.179 |
| 0.0.4 | 2884 | 2 | 68.982 |
| 0.0.5 | 5608 | 3 | 89.984 |
| 0.0.7 | 832 | 1 | 46.981 |
| 1.2.1 median | 193348 | 95 | 2113.982 |

Fit the recovery-minus-attempt duration against the difference in rounded unit counts, through the origin. Among 1, 64, 1024, 2048 and 4096 bytes per unit, 2048 gives the smallest maximum absolute residual (535 µs at 21.9947 ms per unit). The [STM32G0B1 datasheet, table 48](https://www.st.com/resource/en/datasheet/stm32g0b1re.pdf#page=89) gives 22 ms as a typical 2 KiB page erase time. Using that value and the official median alone predicts all five diagnostic waits within 1.794 ms.

This small sample supports size-dependent preparation consistent with page work. Including the 64-byte prefix changes none of these page counts. The data cannot identify whether the prefix counts, which pages were touched, or whether any particular bytes were erased, programmed, accepted or executed. Keep application entry unknown until an independent post-transfer observation distinguishes it.

Run `python -m unittest tools.test_dfu_reads tools.test_keylab_status tools.test_usb_descriptors` to check the portable evidence without a device.

## State reads after RF 08

The [RF 08 data](entry-delay-trial.md) includes the next GETSTATE seen at the beginning of official recovery. It returned 02 (dfuIDLE). Across the seven sessions in the [post-transfer record](after-manifestation.md) plus RF 08 and recovery, all nine captured GETSTATE requests returned 02. All 30,569 captured GETSTATUS replies had bStatus zero and iString zero. There is no indexed error string in those replies. This does not exclude a transient state outside the observed requests.

For a read-only observer, prefer [GETSTATE](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=23) while idle. GETSTATUS can advance the DFU state machine, so leave transfer polling to MCC. The subsequent [standalone reader](dfu-idle-reader.md) verified GETSTATE and idle GETSTATUS on the wire with MCC closed. The local operation getter remains distinct from a device query. A fresh idle query after successful recovery cannot reconstruct RF 08.

## Configuration and interface strings

Two rounds with MCC closed exposed two more strings in Update. The [portable record](../tests/fixtures/usb-string-labels.json) combines both profiles. The [ST USB device library](https://github.com/STMicroelectronics/stm32-mw-usb-device/blob/master/Core/Inc/usbd_def.h#L93-L98) assigns conventional slots 4 and 5 to configuration and interface names. These are library conventions. A USB device can point to other indices.

| String index, language 0x0409 | Update | Normal 1.2.1 |
| --- | --- | --- |
| 1 | Arturia | Arturia |
| 2 | Keylab Essential 3 DFU | KL Essential 61 mk3 |
| 4 | DFU Config | AUDIO Config |
| 5 | DFU Interface | AUDIO Interface |
| 6 | MCU Flash | Firmware Updater |

Index 3 was excluded. The Update configuration references index 2 and the normal configuration uses zero. Both DFU interfaces reference index 6. Strings 4 and 5 are readable without direct references in either captured configuration. This matches the layout in the [ST DFU configuration](https://github.com/STMicroelectronics/stm32-mw-usb-device/blob/master/Class/DFU/Src/usbd_dfu.c#L160-L221) and [alternate interface macro](https://github.com/STMicroelectronics/stm32-mw-usb-device/blob/master/Class/DFU/Inc/usbd_dfu.h#L172-L181). The match does not establish the underlying implementation, memory map or image acceptance policy.

In Update, the driver returned identical text in both runs. The address-filtered capture contained 32 frames covering ten string reads and six GETSTATE replies. The two additional descriptors were 22 and 28 bytes including their headers. All six states were 02. The short USBPcap snapshot verifies request fields, response type and length. Full values were checked separately through the Windows hub. Normal labels were checked through the driver and hub after the owner returned to the program. No firmware transfer was performed.

The [Windows connection record](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ns-usbioctl-_usb_node_connection_information_ex) reported configuration 1 and full speed in both modes. Open pipe counts were 0 in Update and 2 in normal mode. The [hub descriptor request](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ns-usbioctl-_usb_descriptor_request) does not list device qualifier as a supported type. No other-speed capability was inferred or tested.

### MIDI cables in normal mode

The [Rust decoder](../src/firmware/package_audit/usb_modes/public_strings.rs) resolves the ordered embedded jack IDs for each endpoint against the public MIDI strings, following [USB MIDI 1.0](https://www.usb.org/sites/default/files/midi10.pdf#page=18). Cable number is distinct from MIDI channel. No MIDI events were sent.

| Cable | Name suffix | PC to device, endpoint 0x02 | Device to PC, endpoint 0x81 |
| --- | --- | ---: | ---: |
| 0 | MIDI | 7 | 8 |
| 1 | DINTHRU | 9 | 10 |
| 2 | MCU/HUI | 11 | 12 |
| 3 | ALV | 13 | 14 |

Run `.\build.ps1 run --locked -- package-audit` offline for the decoded profiles. The original PC can reproduce the evidence with `python tools/usb_label_evidence.py out/status-4c6579edbd06`. With MCC closed and no transfer active, `python tools/dfu_string_labels.py` checks the Update strings and state. The public cross-check is `python tools/driver_readback.py normal --conventional-labels` or the same command with `update` for that mode.

## Early status and transfer endings

The [manual boot record](../tests/fixtures/dfu-early-status.json) starts in normal 1.2.1 with MCC closed. The owner powered off and held the Update buttons on the next power-on. USBHUB3 reported a disconnect, a new connection and then the Update profile 340.436 ms later. The maximum observed clock deviation was 576 µs. The first GETSTATE completed at 568.988 ms from the connection event.

The reader issued GETSTATE, GETSTATUS and a second GETSTATE at each sample. Only state 02 allowed GETSTATUS. Any status other than 00 00 00 00 02 00 stopped the sequence. All fifteen replies agreed between the driver and USBPcap. The separate language response was excluded. No firmware was transferred.

| Target offset from reader start | Actual GETSTATUS completion from USB connection | Status bytes |
| ---: | ---: | --- |
| 0 ms | 595.997 ms | 00 00 00 00 02 00 |
| 50 ms | 675.990 ms | 00 00 00 00 02 00 |
| 250 ms | 837.989 ms | 00 00 00 00 02 00 |
| 1000 ms | 1626.060 ms | 00 00 00 00 02 00 |
| 3000 ms | 3611.997 ms | 00 00 00 00 02 00 |

The schedule is a target. The first sequence took longer than 50 ms. Time zero is the host connection event, which occurs after power-on. Earlier states and changes between samples remain unobserved. This is a reference for a manual boot with a working application installed.

The [transfer comparison](../tests/fixtures/dfu-transfer-endings.json) checks all 30,569 recorded GETSTATUS responses from nine previous transfers. The same three replies ended every trace in order. They were 00 00 00 00 04 00, 00 00 00 00 05 00 and 00 01 00 00 07 00. The last reply reports manifestation with a 1 ms poll timeout. No later GETSTATUS appears in these captures.

| Subsequent USB profile | Transfers | Time from final GETSTATUS request to reply | Gap before final request |
| --- | ---: | ---: | ---: |
| Normal after official 1.2.1 | 5 | 2.951–2.987 ms | 2.010–2.042 ms |
| Update after RF 04, 05, 07 or 08 | 4 | 2.980–2.982 ms | 2.016–2.022 ms |

Both measured ranges overlap across profiles. The gap starts at the previous reply and includes host activity. The observed intervals cannot isolate device processing time. The [synchronized RF 08 comparison](entry-delay-trial.md) puts disconnection 516.381 ms after the last response for RF 08 and 515.845 ms for recovery. There is no captured DFU verdict during that interval. Neither a validation failure nor a reset after entry can be deduced from the measured responses. Repeating idle reads after recovery cannot recover that interval.

For offline verification run `python -m unittest tools.test_dfu_transfer_endings`. On the capture PC, run `python tools/dfu_boot_report.py out/paired-77520f61f811` and `python tools/dfu_transfer_endings.py`. The reader and paired monitor both support `--from-normal` for the manual test. Keep MCC closed. Never run the idle reader alongside an updater.

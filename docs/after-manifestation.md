# What happens after DFU state 7?

The [paired calibration and seven transfer tails](../tests/fixtures/dfu-tail.json) identify a difference during USB enumeration. None of these observations establishes entry into the custom reset handler.

## Two boots with no transfer

The owner started in Update with MCC closed, powered into Update again, then powered into the official program. Both times the independent hub reader verified the expected configuration on the same port and address. The new paired monitor was passive. No firmware was installed.

| Boot | Connect to USBHUB3 profile | First USB language reply after profile | Later gaps |
| --- | ---: | ---: | ---: |
| Update | 317.097 ms | 6.493 ms | No additional reply |
| Normal | 324.503 ms | 6.828 ms | 25.998 ms, 3.001 ms |

The original USBPcap parser logged successful GET_DESCRIPTOR string index zero responses as timestamped `calibrated` events. The status report discarded these. A different, untimed calibration event at initial GETSTATE must be excluded. [The offline reader](../tools/dfu_tail.py) matches each source to its archived digest, checks the DFU transcript, and takes only the timestamped language replies after the final `00 01 00 00 07 00`.

| Previous transfer | First language reply after state 7 | Replies | Independently verified profile |
| --- | ---: | ---: | --- |
| RF 04 | 951.023 ms | 1 | Update |
| RF 05 | 958.046 ms | 1 | Update |
| RF 07 | 950.991 ms | 1 | Update |
| Stock reference on second PC | 967.999 ms | 3 | Normal |
| RF 04 recovery | 968.006 ms | 3 | Normal |
| RF 05 recovery | 971.017 ms | 3 | Normal |
| RF 07 recovery | 979.007 ms | 3 | Normal |

All eight inter-reply gaps in the four official sessions match the two normal calibration gaps within 14 µs. This characteristic is specific to the observed host stack. The repeated requests are host activity and can occur with MCC closed. A missing response alone cannot identify a mode. Use the verified device profile.

## Where the extra 28 ms went

RF 07 has a separate USBHUB3 trace. Subtract durations within each clock domain without aligning their origins. The state 7 to language interval includes both the time before disconnect and the time after the profile.

| Interval | RF 07 | Official recovery |
| --- | ---: | ---: |
| State 7 to first language reply, USBPcap | 950.991 ms | 979.007 ms |
| Disconnect to reconnect, USBHUB3 | 104.494 ms | 125.228 ms |
| Reconnect to profile, USBHUB3 | 322.849 ms | 330.799 ms |
| Remaining time on both sides of the USBHUB3 interval | 523.648 ms | 522.980 ms |
| Estimated state 7 to disconnect | 517.155 ms | 516.152 ms |

The first reply differs by 28.016 ms. Disconnect through profile differs by 28.684 ms. The residuals differ by only 0.668 ms. The estimates additionally assume that the one measured profile-to-language latency for each mode transfers to the older session. There is no uncertainty bound for that assumption. Treat both estimates as roughly 0.52 s. They cannot time a jump, check, reset or flash operation.

The [RF 07 guest](port-pulse-trial.md) has no descriptor handler. The sustained MCU Flash profile and single language reply show that Update was serving USB again. There is no positive marker of RF 07 execution. A loader decision and a brief application entry followed by an early reset remain observationally compatible. Repeating the same image would provide no unique entry signal.

## Hub reset changes across fifteen reconnects

The [phase record](../tests/fixtures/usb-reconnect-phases.json) replays ten complete USBHUB3 traces with known hashes. There are eight manual boots, three diagnostic attempts, three official recoveries and an independent official installation. Time zero for each reset-change column is the new connection. Disconnected time precedes that origin.

| Transfer | Disconnected | Enumeration begins | First reset change | Second reset change | Enumeration ends | Profile |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| RF 07 | 104.494 ms | 100.210 ms | 150.268 ms | 234.695 ms | 296.968 ms | Update |
| Official after RF 07 | 125.228 ms | 100.473 ms | 150.539 ms | 234.948 ms | 297.417 ms | Normal |
| RF 08 | 104.497 ms | 100.193 ms | 150.256 ms | 234.186 ms | 295.502 ms | Update |
| Official after RF 08 | 125.242 ms | 100.508 ms | 150.572 ms | 234.289 ms | 295.317 ms | Normal |
| RF 08 repeat | 104.452 ms | 100.443 ms | 150.501 ms | 235.471 ms | 296.824 ms | Update |
| Official after repeat | 125.277 ms | 100.488 ms | 150.558 ms | 234.988 ms | 298.311 ms | Normal |
| Official with MCC log | 125.239 ms | 100.067 ms | 150.136 ms | 234.200 ms | 293.505 ms | Normal |

All fifteen reconnects had exactly two USB port reset-change indications. The first was 150.120–150.682 ms after connection and the second was 234.156–235.471 ms after connection. Every indication fell between enumeration start and completion. These events provide no evidence of a processor reset during the preceding disconnect.

The official minus diagnostic disconnected intervals were 20.734, 20.745 and 20.825 ms. The agreement across three pairs suggests a repeatable difference before host enumeration. The observation includes both sides of a disconnect and cannot locate the firmware decision. Manual disconnect intervals include the owner's power-off time and are excluded from the duration comparison.

In the synchronized [RF 08 trial](entry-delay-trial.md), the final state 7 response preceded disconnect by 516.381 ms. Connection resumed at 620.878 ms and Update was identified at 935.611 ms. Under the recorded clock and execution assumptions even the entire interval from the initial GETSTATE request to the Update profile (1123.636 ms) was too short for the 2097.152 ms countdown. The observation excludes a completed countdown on that path. It leaves a skipped application and interrupted execution indistinguishable. The 45 µs spread in detached time across all three RF attempts has no precision guarantee and cannot bound the number of instructions executed.

## Where the synchronized captures diverge

The two RF 08 runs and three official 1.2.1 runs share a common USB and hub time base within each recording. The [independent official run](official-update-timeline.md) also has the MCC log. RF 07 lacks a shared origin and is excluded from the five-run comparison. All five transfers end with the same six DFU status bytes. The different transfer lengths make total download time a poor comparison.

| Interval | RF 08, two runs | Official, three runs |
| --- | ---: | ---: |
| Final GETSTATUS to disconnect | 516.133–516.381 ms | 515.845–530.864 ms |
| Disconnect to reconnect | 104.452–104.497 ms | 125.239–125.277 ms |

After the common final reply, the first interval above overlaps across outcomes. The disconnected interval separates the five observations by at least 20.742 ms. This is a sample gap, with no guarantee of separation on another host or future trial. USBHUB3 observes the port returning before Windows identifies the device. Only the later profile distinguishes Update from normal with independent evidence.

The [stock LCD trace](native-lcd.md#original-build-746-evidence) shows work between entry into the application and the USB pull-up. It includes two six-tick delays and 2107 SPI bytes. The disconnected interval can therefore include application startup. Subtracting either the tick count or the entire sample gap as a bootloader execution time would require physical timing evidence that is absent. RF 08 does not implement this LCD path. These results cannot determine whether it executed briefly.

## Activity after a status reply

Previous logs retained selected replies and a total frame count. They cannot reconstruct the placement of unclassified traffic. The [paired monitor](../tools/paired_usb_monitor.py) now starts a two-second window at the first exact state 7 reply. For up to 256 subsequent frames at the filtered USB address, it retains only relative time, control endpoint zero classification and submission, completion or failed completion using the [USBPcap header](https://desowin.org/usbpcap/captureformat.html). It never records payloads or request identifiers in this window. Overflow invalidates the report.

The [activity report](../tools/usb_activity_report.py) requires the first language exchange as a cross-check after reconnection. It partitions the frames around disconnect, reconnect and profile detection. Events within the observed maximum clock deviation of a boundary stay separate. That deviation does not include all host scheduling or capture latency. A frame is a host-side observation. A completion can be delayed or cancelled. The filter cannot see all bus events, traffic at other addresses, or a processor running with USB detached.

The [physical calibration](../tests/fixtures/usb-idle-window.json) used the optional `--idle-window` trigger, a verified Update profile and a single GETSTATE / GETSTATUS / GETSTATE sequence. With MCC closed, the next control submission appeared 73 µs after idle GETSTATUS. Completion was at 2998 µs. Both offsets exactly matched the independently decoded follow-up transaction in the same USBPcap stream. Clock deviation peaked at 93 µs. No port transition occurred. No firmware was loaded. The [RF 08 repeat and recovery](entry-delay-activity.md) subsequently exercised the state 7 path on hardware. Boundary handling also has synthetic tests.

For any independently scheduled future capture, inspect successful and failed completions before the first disconnect. Compare them to a matched official capture. A different result could narrow the last visible activity of the updater. A positive claim of application entry still requires an application-specific observable absent from the controls. Missing activity alone cannot prove rejection. Keep the idle reader closed during transfers.

```powershell
python -m unittest tools.test_usb_activity
python tools/usb_reconnect_phases.py
python tools/usb_activity_report.py out/paired-27bdcad7eb5d --idle
```

The last two commands replay private logs. For a future paired transfer log, use the activity report without the idle flag.

## Clock and replay

[ETW system time](https://learn.microsoft.com/en-us/windows/win32/etw/wnode-header) and [USBPcap packet timestamps](https://github.com/desowin/usbpcap/blob/master/USBPcapDriver/USBPcapBuffer.c#L485-L492) use different epochs. The [paired monitor](../tools/paired_usb_monitor.py) converts to microseconds relative to one origin. The first attempt stopped before the power cycles because the low-resolution watchdog showed an 8.367 ms deviation. The accepted run used the performance counter and precise system time. Maximum sampled deviation was 11 µs, with no reported ETW losses. This measures watchdog stability only. Capture and scheduling latency remain.

The monitor requires an already verified Update port, USBPcap bus and current address, isolated elevated Python and a fresh session tag. The filter stays at that address. A changed address or an incomplete trace can prevent pairing. The combined session has a five-minute limit and a local stop file. Only relative times and selected metadata are retained. Recheck the profile and address independently after a transition.

Run `python -m unittest tools.test_dfu_tail` for the portable checks. With the private logs present, `python tools/dfu_tail.py` reproduces the record. The two-boot analysis also runs with `python tools/paired_usb_report.py out/paired-2b3c0ee19c54`. For a future pre-existing paired single-transfer recording, the report's `--transfer` option measures state 7 to disconnect directly. The [RF 08 trial](entry-delay-trial.md) subsequently exercised this path on hardware. It requires both streams from the same run and does not apply to RF 07.

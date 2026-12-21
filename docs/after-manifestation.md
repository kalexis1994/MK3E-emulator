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

## Clock and replay

[ETW system time](https://learn.microsoft.com/en-us/windows/win32/etw/wnode-header) and [USBPcap packet timestamps](https://github.com/desowin/usbpcap/blob/master/USBPcapDriver/USBPcapBuffer.c#L485-L492) use different epochs. The [paired monitor](../tools/paired_usb_monitor.py) converts to microseconds relative to one origin. The first attempt stopped before the power cycles because the low-resolution watchdog showed an 8.367 ms deviation. The accepted run used the performance counter and precise system time. Maximum sampled deviation was 11 µs, with no reported ETW losses. This measures watchdog stability only. Capture and scheduling latency remain.

The monitor requires an already verified Update port, USBPcap bus and current address, isolated elevated Python and a fresh session tag. The filter stays at that address. A changed address or an incomplete trace can prevent pairing. The combined session has a five-minute limit and a local stop file. Only relative times and selected metadata are retained. Recheck the profile and address independently after a transition.

Run `python -m unittest tools.test_dfu_tail` for the portable checks. With the private logs present, `python tools/dfu_tail.py` reproduces the record. The two-boot analysis also runs with `python tools/paired_usb_report.py out/paired-2b3c0ee19c54`. For a future pre-existing paired single-transfer recording, the report's `--transfer` option measures state 7 to disconnect directly. The [RF 08 trial](entry-delay-trial.md) subsequently exercised this path on hardware. It requires both streams from the same run and does not apply to RF 07.

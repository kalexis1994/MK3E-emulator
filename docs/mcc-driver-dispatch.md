# KeyLab 61 application transition in the Windows driver

## Result

The [driver audit](../tools/mcc_driver_dispatch.py) links the application-mode call in the [DLL analysis](mcc-app-transition.md) to an interface-class USB request in the installed Windows driver. The local profile selects Arturia's protocol 2 branch. The predicted request is a candidate for the first control operation after DFU state 7. The [previous recordings](entry-delay-activity.md) lack setup fields to identify that operation retrospectively.

The driver initializes a **5000 ms timeout** for this operation. The observed 499.119 and 500.038 ms intervals are measured from submission to the port disconnect. Only the official recovery also has a matched completion, 500.210 ms after submission. That successful completion took about one tenth of the default timeout. The inspected driver path does not establish a fixed 500 ms delay. It also cannot locate a validation step inside the keyboard.

## Static chain

The installed package version is 1.7.0.0. The SYS file version is 5.72.0.0 and its Windows signature verified locally. The binary, API DLL and INF hashes are pinned in the [portable record](../tests/fixtures/mcc-driver-dispatch.json). The profile reader uses only the local installation files and registry. No MIDI, USB or driver control requests are involved.

1. The INF entry for the 61-key model resolves to the x64 hardware section for installation 8. The corresponding [hardware registry settings](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/inf-ddinstall-hw-section) and the installed device parameters both give DFUProtocol 2. This is a driver option independent of the USB interface protocol byte, which also happens to be 2 in Update.
2. The SYS routine reads the DFUProtocol setting and selects a request variant. With this setting the routine selects the alternate branch directly. Inferring the request from bcdDFUVersion or the self-detach bit alone would miss that choice.
3. The audit uses the DLL's existing transition and public mode-query references as two independent landmarks in the driver's dispatch table. The mode getter reads the DWORD at offset 12 of the driver's information result. The mode change reaches a different handler. That handler selects a request based on the intended direction and configured variant.
4. For the return to application mode, the driver prepares a class request to the DFU interface with no data stage. The candidate differs from standard DFU_DETACH. The old monitor's limited request dictionary would have recorded it as other. Many unrelated requests could also produce that label.
5. The USB helper passes the configured timeout through the request submission path to a [kernel event wait](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/wdm/nf-wdm-kewaitforsingleobject). It converts milliseconds to a relative interval in units of 100 ns. The successful wait path returns the lower driver's status. An unsuccessful wait can lead to cancellation. The default was established from file initialization and call-site data flow. It was not measured in running kernel memory.

## Passive comparison

The [timing window](../tools/usb_activity_window.py) checks for the exact predicted setup only after the state 7 trigger. It keeps the request label ARTURIA_APP_MODE_CANDIDATE, direction, family and relative submission/completion times. Matching uses temporary request identifiers. Neither identifiers nor raw setup or firmware data are added to the report. The prediction is specific to this driver profile and the verified Update interface. A matching request cannot prove the identity of the process that issued it or the outcome of the keyboard's boot.

The [report](../tools/usb_activity_report.py) distinguishes three outcomes for app_mode_candidates. A missing field in an older log produces null. An empty list means the classifier was active and saw no match in its bounded window. A nonempty list retains all candidate events, including submissions without a recorded completion. A failed completion remains separate from a successful one.

The recognition logic has synthetic coverage. There has been no new physical transfer. During a future independently scheduled recording, compare the paired candidate's timing to disconnect and to the independently verified returning profile. A mismatch would challenge the assumed branch. Even a match only identifies the host operation.

The [official transfer check](../tools/official_mode_transition.py) runs offline with a paired capture directory as its argument. It checks the normal return profile, the 3023 busy/idle pairs, the first request and a single matching setup with a successful completion before reconnect. It reports a signed completion offset from disconnect. A match is a host observation. The capture omits the firmware payload and cannot authenticate its contents. Older logs without the classifier are deliberately rejected.

## Offline verification

Run `python tools/mcc_driver_dispatch.py` on the original installation and `python -m unittest tools.test_mcc_driver_dispatch tools.test_usb_activity tools.test_entry_delay_activity` for local and portable checks. The audit rejects a changed package or conflicting registry settings. All paths are read-only. No device or active MCC session is required.

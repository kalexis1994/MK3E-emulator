# KeyLab 61 mk3 · first DFU upload response

The physical keyboard was running the restored stock application before a manual Update boot. The operator kept MCC closed. The 27-byte Update profile matched on the same port. The [probe](../tools/dfu_upload_probe.py) opened the pinned Windows driver and checked that the device was idle. The test requested the start of the device-selected firmware file once. No file data was obtained. No memory address was selected. There was no download, erase, error clear, retry or driver change.

## Matched observation

The [sanitized record](../tests/fixtures/dfu-upload-probe.json) pairs the API result with the address-filtered USBPcap trace. The capture recorded seven completions across fourteen frames. The independently issued follow-up reads checked the state twice and requested the error status once. The probe's driver handle had already closed before those reads.

| Observation | Result |
| --- | --- |
| First state, status and state | Idle, status zero, idle |
| DFU_UPLOAD | First block, 64 bytes requested, 0 returned |
| Windows driver API | 0xEF000004 |
| USB completion | 0xC0000004 after 1,999 µs |
| Two later GETSTATE replies | 0x0A, dfuERROR |
| Final GETSTATUS | 0F 00 00 00 0A 00 |
| After a normal power cycle | Operator confirmed recovery and Windows matched the 215-byte normal profile on the same port |

The [Windows SDK](https://raw.githubusercontent.com/microsoft/win32metadata/main/generation/WinSDK/RecompiledIdlHeaders/shared/usb.h) identifies the USB completion as USBD_STATUS_STALL_PID. The [USB DFU specification, Table 6.1 and section 6.2](https://www.usb.org/sites/default/files/DFU_1.1.pdf) identifies status 0x0F as errSTALLEDPKT and leaves the uploaded content selection to the device. The driver result alone would not establish a device-side error. The wire completion and subsequent device status agree.

The interface advertises upload support. This specific request stalled. These observations cannot establish the reason for rejection, the existence of read protection, any accessible memory range, or the cause of the earlier logo trial outcome. No evidence of access to the loader was obtained. Use the offline fixture for regression checks, without repeating the hardware request.

Run `python -m unittest -q tools.test_dfu_upload_probe tools.test_keylab_status tools.test_dfu_idle_reader tools.test_usb_activity` for offline checks. The passive status parser only recognizes the first upload when explicitly enabled. It records length and status without file contents.

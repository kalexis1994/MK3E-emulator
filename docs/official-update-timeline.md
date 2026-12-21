# Official 1.2.1 with MCC, USBPcap and USBHUB3

The KeyLab Essential 61 mk3 started in Update. The operator accepted the official 1.2.1 offer once and saw the logo and program return. Windows confirmed the normal 215-byte configuration. Both passive monitors stopped, MCC closed and the installed log configuration matched the original SHA-256. The local package matched the known official hash before the test. The capture excludes firmware data, so it cannot verify the installed bytes.

## What occupied half a second

The [first EP0 request](../tests/fixtures/official-update-timeline.json) after the final GETSTATUS matched the exact setup predicted by the [Windows driver audit](mcc-driver-dispatch.md). There was one match, with a successful completion paired by request identifier. Submission to completion took **499.885 ms**. This directly identifies a host request to switch to application mode during an installation that returned to normal. The interval alone cannot indicate rejection. It does not tell us how the controller spent that time or whether earlier RF 08 trials issued the same request.

| Observation | Time relative to final GETSTATUS | Source |
| --- | ---: | --- |
| Status zero, DFU state 7 after 3023 busy/idle pairs | 0 ms | USBPcap |
| Application-mode request submitted | +16.897 ms | USBPcap |
| Progress loop exited at MCC state 5 | approximately +31 to +41 ms | MCC clock model |
| Port disconnect reported | +516.614 ms | USBHUB3 |
| Matched successful completion | +516.782 ms | USBPcap |
| Port reconnect reported | +641.853 ms | USBHUB3 |
| Normal profile identified | +964.026 ms | Hub profile |
| First language reply | +971.002 ms | USBPcap |
| Outer operation completed | approximately +1806 to +1816 ms | MCC clock model |

The two USB sources share an origin. Their 168 microsecond difference between completion and disconnect falls inside the observer's 654 microsecond clock guard. Their physical ordering is unresolved. The guard measures clock drift during the session and cannot quantify all event delivery delays.

## The MCC result

The log contains 1187 debug samples and 60 progress notices. The first full sample showed 193412 of 193412 bytes while still In Progress. The next sample, 25 ms later, showed Entering App Mode and the poll exit was 5. The outer operation reported completion 1775 ms later. These intervals come from MCC alone. A successful run can end polling at 5 without observing 6.

The [offline comparison](../tools/official_update_timeline.py) uses the private USB clock origin and original Windows log creation time. It assumes creation occurred between logger initialization and the first marker at 8 ms and allows a millisecond for quantization. The resulting ranges are nominal. Filesystem timestamp error, logging latency and cross-clock error remain unbounded. Keep raw logs, clock references and device metadata private. Copying the log can change the creation time.

To replay on the original PC use `python tools/official_update_timeline.py PAIRED_FOLDER ORIGINAL_LOG`. The paired monitor's optional `--mcc-clock` flag retains the local reference separately from the portable report. Run `python -m unittest tools.test_official_update_timeline` for the portable checks. No USB access is needed for replay.

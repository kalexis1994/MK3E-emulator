# MCC progress, download and cleanup

## What the desktop can report

The [offline audit](../tools/mcc_update_flow.py) checks the locally installed x64 MCC 1.23.1.152 and Arturia USB MIDI API 5.13 by SHA-256. It reads file bytes with Python and Capstone 5.0.7. It opens no USB handles, runs neither binary and makes no driver calls. The [portable report](../tests/fixtures/mcc-update-flow.json) records static observations. A particular execution on the KeyLab was not traced.

The [earlier Ghidra work](update-package.md#update-messages-in-the-local-mcc-executable) found the diagnostics shared by the update paths. The new analysis resolves four indirect calls in the routine at MCC RVA 0x4A3430. The initializer constructs a manager at 0xAE9F80. Its virtual table identifies TUSBAudioDeviceManager via MSVC runtime type information. The updater passes the field at offset 8 through a dispatch wrapper. The manager embeds the API table at offset 0x18. Accounting for that offset links virtual methods to names resolved with GetProcAddress and exported by the DLL.

| MCC call site (RVA) | Manager method | API | Role on this path |
| --- | --- | --- | --- |
| 0x4A3704 | 0xAEB780 | TUSBAUDIO_LoadFirmwareImageFromFile | Load the selected image on the host |
| 0x4A3877 | 0xAEBB20 | TUSBAUDIO_StartDfuDownload | Start work in the DLL |
| 0x4A39B2 | 0xAEBC40 | TUSBAUDIO_GetDfuStatus | Read local progress fields |
| 0x4A36C2, 0x4A388A, 0x4A423A | 0xAEBE00 | TUSBAUDIO_EndDfuProc | Cleanup on several paths |

The script checks instruction landmarks, names, imports, table entries and branch destinations on the pinned builds. This is a targeted static reconstruction. It cannot prove the runtime types, branch selections or order of asynchronous notifications for either installation.

## Three separate meanings of state

The DLL getter at 0xDCB0 reads four fields under locks. Its only direct calls are critical-section operations. The worker writes the state and error fields that the getter reads. The MCC adapter translates the first field through a seven-entry jump table at 0xAEBDDC. Its label table has an additional Busy entry at index 2 skipped by this translation.

| DLL value | MCC value | MCC label | Progress loop condition |
| ---: | ---: | --- | --- |
| 0 | 0 | Idle | Continue |
| 1 | 1 | Initializing | Continue |
| 2 | 3 | Entering Dfu Mode | Continue |
| 3 | 4 | In Progress | Continue |
| 4 | 5 | Entering App Mode | Exit |
| 5 | 6 | Finished | Exit |
| 6 | 7 | Failed | Exit |

The worker can publish DLL state 4 on a conditional path before returning. Its caller at 0x13260 stores 5 on a zero return or 6 and an error on a nonzero return. MCC can leave its polling loop as early as Entering App Mode. The code checks the API result separately from the translated state. A progress label alone does not establish that an application booted.

The device's six-byte [DFU status](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=22) is a third namespace. Both RF 08 and stock ended their observed GETSTATUS replies in state 7 (dfuMANIFEST), with status zero. MCC's internal label for 7 is Failed. Substituting one value for the other would incorrectly classify both recordings. The emulator should store host progress, device status and observed USB profile separately.

## How MCC chooses the download result

The [result audit](../tools/mcc_download_result.py) follows two representations of the worker error. On failure the worker stores a 32-bit value at offset 0x1B4 in its subobject, which starts at offset 0x1E0 in the API context. The getter reads the same field at 0x394 and forwards it through the fourth output of the public export. The adapter copies the low byte into the progress record at 0xAEBCBA. For DLL state 6 the jump table also copies the full value into EDI at 0xAEBD0B. The full value reaches MCC's result translator at 0xAEBDAE.

A concrete example is the rediscovery counter limit. On the search branch after the application transition, exhausting that counter can return 0xEE000003 at DLL RVA 0xBB3B. The caller at 0x1308C propagates the failure. If MCC polls the worker in that failed state, the progress byte is 3. The translator compares the full value at MCC RVA 0xAEF0A8 and produces manager result 4, whose label is **Timeout**. Reading 3 as a device-reported DFU write error would be incorrect. This counter is separate from the driver request timeout and the measured half-second USB interval.

| Ordinary terminal poll | Per-entry flag | Path |
| --- | --- | --- |
| Nonzero manager result | False | Manager error table at 0x4A4075 |
| Zero result, MCC state 5 or 6 | True | Success text and cleanup |
| Zero result, MCC state 7 | False | Byte-dependent fallback |

The fallback text suggesting a disconnected device exists in the binary. The normal worker failure stores a nonzero result and its translation takes precedence. Reachability of that fallback in a real run remains unverified. Stalled progress has a separate failure exit at 0x4A3D2F. The outer entry loop checks a separate flag at object offset 0x51 before deciding whether to propagate a failed entry. A true per-entry flag at Entering App Mode can therefore precede the final worker outcome. The audit cannot identify the source of the user's dialog from its wording alone.

The local Resources/log.conf has its LogMCC output directive commented out. No matching file was found at the configured desktop location. The configuration was left unchanged. The [logging audit](mcc-logging.md) maps the translated exit state to a usb notice. A future trace should distinguish the last translated progress sample, the manager result and any later error opening the ports. Neither the USB capture nor this static analysis determines which branch ran during RF 08.

## Where the half second remains unexplained

The MCC polling loop uses the performance counter and a 25,000,000 ns deadline increment. A conditional counter advances by 25 and compares against 30,000 on a repeated state outside In Progress. These are nominal host values. The worker can issue USB transactions between polls.

The DLL cleanup path calls a helper with 200 at two sites. It can repeat the second wait. The helper uses [WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject), where the argument bounds a wait in milliseconds and a signal can end it earlier. On the common final path MCC stores the result flag from R15B immediately after the cleanup call. The cleanup return in EAX does not supply that flag at this site.

Neither interval identifies the first control operation observed after state 7 in the [second RF 08 trial](entry-delay-activity.md). The existing logs lack a timestamp for each MCC operation and cannot recover the request type for that interval. The next discriminating observation is a passive, time-aligned record of the host's progress phase and first control request category during an independently scheduled transfer. A match would help locate the host operation. Proving device entry still requires an observation unique to the guest.

The [subsequent DLL audit](mcc-app-transition.md) follows the download worker past its last GETSTATUS, including the clock rounding and rediscovery branches.

## Reproduce

Run `python tools/mcc_update_flow.py` on the pinned installation and `python -m unittest tools.test_mcc_update_flow` for portable checks and optional live-file replay. The audit fails on unrecognized binary hashes. No firmware installation or running MCC process is required.

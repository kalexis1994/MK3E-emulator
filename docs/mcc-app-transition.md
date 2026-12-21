# From the last DFU response to application mode

This [offline report](../tests/fixtures/mcc-manifest-timing.json) extends the [MCC host analysis](mcc-update-flow.md) through the Windows API DLL. The two local binaries were read as data. All addresses below are DLL RVAs unless explicitly marked MCC. No live transfer was performed during the audit.

## Why the recorded status stream ends at 7

The [KeyLab Update descriptor](../tests/fixtures/physical-update-usb.json) has attributes 0x0B. The manifestation tolerance bit is clear under [USB DFU 1.1](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=19). Both [recorded transfers](entry-delay-activity.md) ended with status zero, a one-millisecond poll timeout and state 7.

On the ordinary download path, the worker reads the descriptor and passes its buffer to the download helper at 0x12FA8. After the final status read, the state 7 path at 0xB2D0 consumes the reported poll interval when positive. With polling budget left and no cancellation, the test at 0xB2F5 examines that tolerance bit. A clear bit branches to the helper's zero return at 0xB35F. A set bit leads to another status read. This explains how the two recordings can end with identical status bytes and different subsequent profiles. The zero return covers this stage of the host operation only.

## Conditional handoff and rediscovery

MCC computes a last-entry boolean at 0x4A3056. The observed manager implementation selects the application transition and rediscovery path for the last entry. This describes the host loop over selected entries. The official package contains multiple model variants. Their total archive count does not give the number of iterations on a particular keyboard.

1. After a successful download helper return, the DLL can skip the transition or publish worker state 4, translated to MCC state 5, Entering App Mode. MCC may already leave its progress loop here.
2. On the rediscovery branch, the worker builds a list of device instance IDs before requesting the switch. This can add host work to the interval before the next USB submission.
3. The same helper is called with opposite mode choices on entry to Update and on return to the application. The latter call at 0x13047 goes through [DeviceIoControl](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-deviceiocontrol). Pending I/O can enter a repeated wait. The routine does not establish a fixed half-second timeout. A failure path returns the error without the subsequent success sleeps.
4. On success, the worker makes an indirect call on the current device object and requests nominal sleeps of 200 and 1000 ms. When rediscovery is enabled, the second sleep precedes a search for a new instance. The search compares Windows device instance IDs with the previous list, skips matches and attempts to open a candidate. A retry path advances its counter by 100 with a default limit of 120000. The counter is a nominal budget. Some errors return immediately.
5. The [control-flow checks](../tools/mcc_transition_path.py) find an explicit Update-mode check at 0x12B5E after opening a device on the way into Update. The return path at 0x1308C has no direct call to that predicate after rediscovery. The open helper consumes byte 8 of a device information result. The public mode getter tests the DWORD at offset 12 of the same result type. A successful open alone cannot establish application entry. Different device-interface filters, the underlying driver, other host routines or application callbacks may impose additional checks.

## Placing the waits

The sleep helper at 0x7120 uses [GetSystemTimeAdjustment](https://learn.microsoft.com/en-us/windows/win32/api/sysinfoapi/nf-sysinfoapi-getsystemtimeadjustment) on the positive-delay path. A separate read on this PC after recovery returned 156250 units of 100 ns for the time increment. Rounding 15.625 ms up gives a 16 ms unit. With this input the helper rounds requests of 1, 100, 200 and 1000 ms to [Sleep](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-sleep) arguments of 16, 112, 208 and 1008 ms respectively. Neither the increment during the original transfers nor actual thread wake times were measured.

| Interval from the paired recordings | RF 08 | Official recovery |
| --- | ---: | ---: |
| Final status to first USB submission | 17.014 ms | 30.826 ms |
| Difference from the modeled 16 ms argument | 1.014 ms | 14.826 ms |
| First submission to disconnect | 499.119 ms | 500.038 ms |

The model is compatible with the first interval. The differences include scheduling uncertainty and cannot be assigned to enumeration. The half-second interval starts at the later submission. If that submission belongs to the mode change, the two long success sleeps occur downstream of the call. Neither recording ties that USB operation to the DLL call. Only the recovery linked the submission to its completion, and the request remained unclassified. There is no conclusion about rejection, execution or reset.

The [Windows driver audit](mcc-driver-dispatch.md) subsequently identified the installed request variant and its default timeout. This provides a passive classification target for future captures.

## Reproduction and evidence limits

Run `python tools/mcc_manifest_timing.py` with the pinned host files and Capstone. Run `python -m unittest tools.test_mcc_manifest_timing tools.test_mcc_update_flow` for portable tests and local replay where available. The input time increment is frozen to reproduce this particular calculation. The analysis follows direct branches inside individual routines, treats calls as returning and checks selected instructions across calls. It does not reconstruct runtime arguments or trace asynchronous callbacks.

A useful next observation is a timestamped mode-change I/O submission and completion correlated with the first post-status USB request. The existing logs lack that association. A prior successful application boot is independently supported by the owner's visible program and normal USB profile. The RF 08 timing still leaves early interruption and rejection unresolved.

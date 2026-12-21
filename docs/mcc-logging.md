# MCC logging during firmware diagnostics

## What to measure

The [offline audit](../tools/mcc_log_landmarks.py) checks the installed executable against its pinned hash. Its [portable output](../tests/fixtures/mcc-log-landmarks.json) lists eight log sites. The installed configuration omits an explicit usb threshold and comments out OutputFile. The executable recognizes both path separators and checks ExtendedFilename before adding a suffix. The file output path precedes the console logging check. The session tool leaves LogInRelease alone.

| Category | Level | Log event | Interpretation |
| --- | --- | --- | --- |
| init | notice | MIDI Control Center started. | Startup calibration marker |
| exit | notice | MIDI Control Center closed. | Shutdown marker |
| midi | notice | Beginning firmware burn... | Start of the outer operation |
| usb | notice | Firmware Update Progress | Host progress sample |
| usb | error | The device is blocked in | Stalled progress counter |
| usb | notice | Finished | Translated MCC state at the ordinary polling exit |
| midi | notice | Firmware burn completed. | Outer success branch |
| midi | error | Error during burn | Outer failure branch |

The most useful field is the number following Finished. MCC passes a progress record at stack offset 0x40 to its status method at 0x4A39B2. The ordinary terminal branch checks that field against the range 5 through 7. At 0x4A3DD8 the logger reads the same field before writing the message at 0x4A3DFB. The [manager result](mcc-update-flow.md#how-mcc-chooses-the-download-result) is checked later. Keep the following implications separate.

- **5** means Entering App Mode. The worker may still be running.
- **6** means Finished in the translated progress record.
- **7** means Failed in the translated progress record. Wire state 7 means manifestation.
- A missing line is inconclusive. The stalled counter and early failures have separate exits.

The formatter subtracts a logger origin at offset 0x170 and divides the difference in 100 ns units by 10000. It prints relative milliseconds, thread ID, category, severity and text. A millisecond value from this log cannot be subtracted directly from a USBPcap offset. A shared reference and its uncertainty are still required. A matching log message alone cannot establish bootloader rejection or execution of custom code.

## Startup calibration

The [live startup summary](../tests/fixtures/mcc-log-startup.json) records one manual launch. The startup marker appeared at 7 ms and the shutdown marker at 53246 ms on the logger clock. Both USB warnings concerned mutex initialization. The two lines establish that the USB category was active. They provide no evidence about device responses. The capture included no update markers. The raw log remains in the local session folder.

The helper restored the original configuration as soon as the log had content. Its SHA-256 matched CONFIG_HASH after MCC closed. The shutdown line confirms that logging continued in the running process after that restoration. No firmware was installed. The updater messages and the offset between MCC and the USB clock remain unverified.

1. Keep MCC closed until the operator is available. Run `python tools/mcc_log_session.py` from the repository on the original Windows installation. The script does not launch MCC. It checks both local hashes and creates a unique session under LocalAppData/KeyLab61Lab outside the repository.
2. Once ready, the operator opens MCC manually once, dismisses any update offer without installing anything, waits for the normal window and closes MCC. The script restores the original configuration as soon as the log has content or after 180 seconds. MCC may continue using the loaded configuration until closed.
3. Confirm the restoration message and verify the installed configuration hash against CONFIG_HASH. Check the local startup.log using `python tools/mcc_log_report.py PATH`. A recognized startup marker validates the basic format. It cannot establish that the updater path ran.
4. Keep raw logs private. The report emits only selected event kinds, relative times, a sample count and translated exit states. It omits message contents, paths and thread IDs. The parser has live startup and shutdown evidence. The [official installation](official-update-timeline.md) also validated the live progress and completion messages. Failure cases remain synthetic.

The scoped settings keep DebugAllFlag disabled. MCC may include other messages under existing thresholds. Configuration staging needs a writable directory and same-volume hard links. The original file remains linked as original.conf in the session folder during activation. If the helper is forcibly terminated or reports a concurrent edit, inspect the saved and current files before restoring. Avoid overwriting another writer's changes.

## Offline checks

Run `python tools/mcc_log_landmarks.py` and `python -m unittest tools.test_mcc_log_session tools.test_mcc_log_report`. The tests never change the installed configuration.

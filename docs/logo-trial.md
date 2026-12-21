# Fixed RF TEST logo on the 61-key application

This experiment uses the original build 746 as a control. It changes only the first eight rows of the startup graphic in the 61-key member. The label is static. The previous emulator overlay reported live registers at the logo send. The fixed pixels in this experiment contain no register data or additional instructions.

## Artifact checks

The [builder](../src/firmware/package_audit/logo_trial.rs) requires the pinned local 1.2.1 archive. It locates the initialized data for the startup buffer and matches all 1,024 logo bytes against the digest of the original SPI frame. Only the top 128 columns of page zero are eligible for changes. The modified image is private and excluded from Git.

| Check | Result |
| --- | --- |
| Original archive SHA-256 | `c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93` |
| Experimental archive SHA-256 | `f1acbafb68b04676435c04af6e49d46f6413d274bb413673eb7051ec287ec4c7` |
| Archive size | 581,399 bytes for each |
| 61-key payload | 99 differing data bytes |
| Additional differences | Eight bytes in two ZIP CRC32 fields |
| Identical | Manifest, all member headers, executable code, other models, version number and file sizes |

The [A/B replay](../src/emulation/lcd_trace/stock_marker.rs) starts two fresh emulated processors. The second receives the application extracted from the reconstructed ZIP without a RAM overlay. Both execute the same 321,158 instruction addresses through the first D+ request. Transfer 37 alone changes out of 58 display transfers. The standard image loader still requires the exact original payload. The test suite also rejects an additional difference outside the first page. Independent Python ZIP inspection verified the source and candidate after the write.

## Observation criteria

The distinctive observation is two copies of RF TEST with opposite contrast above ARTURIA during startup. A normal USB profile or version string cannot distinguish these images. The three observers are the MCC log, USBPcap filtered to the Update device address and USBHUB3 filtered to the bound port. They exclude firmware content. A successful DFU sequence alone cannot verify stored bytes. A return to MCU Flash alone cannot establish a particular validation rule or a CPU reset.

## Paired physical result

**The experimental package ended in Update. Do not repeat this installation.** The owner reported an MCC error and a continuous Update screen with no visible RF TEST marker. The original 1.2.1 restored the keyboard on the next transfer. The same MCC process logged both operations. The two USB sessions ended without reported capture errors. The 215-byte configuration matched the normal reference after recovery. MCC closed and the original logging configuration was verified.

| Observation | RF TEST | Original recovery |
| --- | ---: | ---: |
| MCC transferred | 193,412 / 193,412 | 193,412 / 193,412 |
| DFU busy/idle pairs | 3,023 | 3,023 |
| Last GETSTATUS | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| MCC poll exit | 5 | 5 |
| App-mode control transfer | 499.794 ms | 499.547 ms |
| Disconnected interval | 104.464 ms | 125.185 ms |
| Profile after reconnect | Update | Normal |
| MCC completion log after poll exit | 2,705 ms | 1,791 ms |

Both captures contain the identified application-mode request and a successful completion. The host also logged burn completion twice, despite the first visible error. The layer responsible for the dialog is unresolved. The first disconnected interval was 20.721 ms shorter than the recovery. Neither duration measures the application entry point.

The experiment preserves the vendor toolchain output for all executable code, vectors and layout. A different compiler or missing custom startup code cannot account for the difference between these two local images. The result is consistent with an image-dependent decision or an early failure. It does not establish what was stored, which component made a decision, whether the application executed or any particular integrity mechanism.

The [portable comparison](../tests/fixtures/logo-trial.json) excludes raw traffic, identifiers and MCC log text. To reproduce on the original machine, use the [offline analyzer](../tools/logo_trial_report.py) with the two paired session folders in trial and recovery order and the shared log via `--mcc-log`. The analyzer verifies log pairing and transfer sequence before comparing the observations. Use `python -m unittest tools.test_logo_trial_report` to check the portable record.

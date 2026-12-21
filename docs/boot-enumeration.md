# KeyLab USB enumeration after reconnect

The second observed control transaction failed in both manual boots, including the one that reached the normal program. Its position alone cannot identify a firmware rejection.

## Physical control run

The KeyLab Essential 61 mk3 started in normal mode. The operator power-cycled it into Update, then power-cycled it back into the normal program on the same port. MCC stayed closed. The paired monitor observed Windows traffic passively. There was no firmware transfer or diagnostic request. USBHUB3 reported no lost events. The measured clock guard was 68 µs.

The first three EP0 transactions captured at the selected address after Windows identified each profile had the same request types, lengths and results. The device descriptor contents can differ by profile.

| Position | Windows request | Requested bytes | Returned bytes | Completion |
| --- | --- | ---: | ---: | --- |
| 1 | Device descriptor | 18 | 18 | Success |
| 2 | Device Qualifier descriptor | 10 | 0 | STALL |
| 3 | Supported languages | 256 | 4 | Success |

The [Windows USB header](https://raw.githubusercontent.com/microsoft/win32metadata/main/generation/WinSDK/RecompiledIdlHeaders/shared/usb.h#L273) maps `0xc0000004` to `USBD_STATUS_STALL_PID`. The qualifier describes operation at the other speed. A full-speed-only device should stall this request according to [Infineon AN57294, Device_Qualifier Descriptor](https://www.infineon.com/assets/row/public/documents/cross-divisions/42/infineon-an57294-usb-101-an-introduction-to-universal-serial-bus-2.0-applicationnotes-en.pdf#page=29). The subsequent language request succeeded in each boot.

## Historical comparison

The five older two-second windows retained EP0 phases and language response times. The comparison excludes the application-mode transaction before disconnect, then counts completed EP0 transactions from one after reconnection. It checks the observed profile against its corresponding manual boot.

| Transfer | Returning profile | Completions | Failed position | Language positions |
| --- | --- | ---: | ---: | --- |
| RF08 repeat | Update | 11 | 2 | 3 |
| RF08 recovery | Normal | 21 | 2 | 3, 12, 13 |
| Official 1.2.1 | Normal | 21 | 2 | 3, 12, 13 |
| Logo trial | Update | 11 | 2 | 3 |
| Logo recovery | Normal | 21 | 2 | 3, 12, 13 |

All five match on these measures. The older records omit the second request type and numeric completion status. Its identity remains unknown. These counts describe this host and capture window. Traffic at other addresses and processor activity while detached are outside the observation.

## Reproduce offline

The [portable evidence](../tests/fixtures/boot-enumeration.json) contains control metadata and source hashes. The last command requires the local paired session and five historical pairs under the same `out` directory.

```powershell
python -m unittest -q tools.test_enumeration_window
./build.ps1 run --locked -- replay-update --output out/update-portable
python tools/boot_enumeration_report.py out/paired-2badfb66e616
```

[Update replay](update-replay.md) models the observed qualifier STALL and EP0 recovery on the next SETUP. It checks the three common transactions against both profiles. The subsequent Update idle state is a model prediction. The control run never polled DFU. The separate [DFU upload observation](../tests/fixtures/dfu-upload-probe.json) includes a later status read showing persistent `dfuERROR` even after EP0 recovered.

For future observations, `paired_usb_monitor.py --enumeration` selects passive manual boot monitoring from a normal baseline. The standard manifestation window also retains control metadata. The collector pairs submissions and completions in memory, limits each window to 256 records and omits payloads, serial strings and transaction identifiers. The report checks source hashes, ordering, completeness and the alignment of language replies.

Both [candidate paths](boot-paths.md) still fit a return to Update. Distinguishing them requires evidence tied to that boot, such as a response unique to the application or a loader diagnostic explicitly reporting rejection. A successful enumeration identifies the responding profile only.

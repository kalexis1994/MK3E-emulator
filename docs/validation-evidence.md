# What the USB records reveal about boot validation

The most informative control is [the logo trial](logo-trial.md). The executable, 61-key member header, vector table and length are identical to the official application. The selected member differs in 99 display bytes. The keyboard returned to Update. The official recovery returned to the program. Both applications can answer the normal MIDI identity inquiry when started directly in the emulator.

## What the observations distinguish

| Prediction | Observation | Consequence |
| --- | --- | --- |
| A failed trial must report a DFU error or stop status polling early | The logo transfer and nine official transfers of the same size have identical ordered reply bytes through manifestation | This prediction fails. A check whose result stays internal is still possible. |
| The mode switch must fail at the USB level if the next profile is Update | The logo trial and RF05 repeat both completed that request successfully and returned to Update | A successful USB completion cannot serve as an acceptance signal. |
| Changing only the logo prevents the application from serving MIDI identity on the modeled startup path | Both application images answer exactly like the physical normal-mode reference | This mechanism does not reproduce in the direct-boot model. Hardware conditions on handoff are unknown. |
| A check of only the common member header and vectors determines the different outcomes | The two archived inputs agree on those fields | Such a deterministic rule alone cannot distinguish the two local members. What MCC sent and what the loader stored remain unverified. |

### Local file positions and the observed reply stream

The [offline comparison](../tools/logo_transfer_comparison.py) reads the two pinned archives without extracting or writing a firmware file. It compares the uncompressed 193,412-byte members and checks each input status trace against its existing digest. Across ten sessions it verifies the same 6,048 replies per run, in order. These comprise one GETSTATE, 3,023 busy/idle pairs and one manifestation status. The [portable comparison](../tests/fixtures/logo-transfer-comparison.json) records the result and provenance.

The separate [official UCX observation](../tests/fixtures/stock-ucx-1.2.1.json) saw 3,022 full 64-byte transfers and a final four bytes. If the experimental session used sequential member order including the 64-byte prefix and one status pair per block, the changed bytes align as follows. Ordinals start at one and refer to file chunks. USBPcap retained no outbound firmware data.

| Member block | Changed bytes | Observed corresponding status states under this mapping |
| ---: | ---: | --- |
| 2,962 | 50 | 4 then 5 |
| 2,963 | 44 | 4 then 5 |
| 2,964 | 5 | 4 then 5 |

Under this mapping the first busy response took 2.115 s and finished 26.643 s before the idle reply preceding the changed region. The initial wait therefore cannot represent inspection of the later logo bytes from this download. All three pairs took 27.000 ms together, from the preceding idle completion through the third idle completion. There were another 59 pairs and 536.001 ms until the final GETSTATUS. The nine normal controls spanned 26.995–27.011 ms and 535.986–536.014 ms respectively. These timings include Windows and the transfer schedule. The equality of the reply streams holds independently of the file-order assumption.

### What follows the last status

The [Rust replay](../src/emulation/update_replay/validation_evidence.rs) checks the frames at the filtered USB address from the last status through port reconnection. Five sessions recorded an identifiable mode request, covering one official update, the logo pair and the RF05 repeat pair. Each shows exactly the submission and successful completion of that outbound request before reconnection. Its requested data length was zero. No separate read returned a validation verdict in that interval. The two RF08 repeat windows lack the required request identification and stay outside this count.

The test uses the USBHUB3 connection change as its cutoff. The first subsequent captured frames occur more than 300 ms later. Host completion timestamps can trail the hub disconnect, so their relative order cannot locate a CPU decision. The observation covers one USB address. It cannot see a disconnected processor, an exchange on a different address or a silent decision during the download.

### Direct application control

The [application experiment](../src/emulation/entry_observations/logo_usb.rs) starts two independent Unicorn instruments using build 746 and an in-memory copy checked against the original trial payload digest. It confirms the 99 differing startup bytes, advances each instrument by 370 scans, enumerates virtual USB and sends a MIDI identity inquiry. The 18-byte device descriptor, 215-byte configuration, eight port labels and 17-byte identity response match the [physical normal reference](../tests/fixtures/physical-usb.json) in both runs. The displays also match at the end.

This experiment begins at each application reset vector. It cannot show whether physical flash matched the file, which state the loader would have handed over or whether the real CPU reached the first instruction. A live application response tied to the attempt would establish execution. An explicit loader diagnosis tied to that attempt could establish rejection. The current captures contain neither.

## Offline reproduction

```powershell
python -m unittest -q tools.test_logo_transfer_comparison tools.test_usb_entry_repeat
python tools/logo_transfer_comparison.py
./build.ps1 run --locked -- replay-update --captures out --output out/validation-study
./build.ps1 run --locked -- entry-observations --output out/validation-study
```

The Python comparison requires the two private archives and local status logs. The Rust update replay also supports portable mode by omitting `--captures out`. Checks requiring the raw logs then report null. The direct boot uses the installed official package and recreates the existing test image in memory only.

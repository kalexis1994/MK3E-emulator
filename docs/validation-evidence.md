# What the USB records reveal about boot validation

The most informative control is [the logo trial](logo-trial.md). The executable, 61-key member header, vector table and length are identical to the official application. The selected member differs in 99 display bytes. The keyboard returned to Update. The official recovery returned to the program. Both applications can answer the normal MIDI identity inquiry when started directly in the emulator.

## What the observations distinguish

The [OpenLab comparison](community-firmware.md) identifies one concrete file-level difference between all sampled official and experimental 61-key images. The application checksum in the logo trial is inconsistent with the changed application. The original header still passes the separate header check. No captured response identifies the enforcing component.

| Prediction | Observation | Consequence |
| --- | --- | --- |
| A failed trial must report a DFU error or stop status polling early | The logo transfer and nine official transfers of the same size have identical ordered reply bytes through manifestation | This prediction fails. A check whose result stays internal is still possible. |
| MCC's "Entering App Mode" means the loader has completed the switch | The message falls inside the still-pending outbound control request in all three aligned transfers | The message records host progress. It cannot confirm handoff. |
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

### What the MCC byte counter measures

The [counter replay](../tools/mcc_progress_alignment.py) binds two local MCC logs to three pairs of USB and port traces by digest. The [portable results](../tests/fixtures/mcc-progress-alignment.json) contain only selected measurements. Each burn started with PID 652 (0x028C) in DFU mode. All three counters reached 193,412 bytes. This matches a whole member including the prefix. All three model variants have this length, so length alone cannot identify the selected file.

The replay tests whether a counter of N bytes corresponds to rounding N/64 up to the number of completed busy replies (state 4) or completed download-idle replies (state 5). The last four bytes count as one block. For each sample it tests whether the completion count can match at any point in the nominal logger window. It then intersects the allowed clock offsets for all samples in each transfer.

| Transfer | Samples | Misses using busy | Misses using idle | Minimum extra margin for one offset using idle | Next profile |
| --- | ---: | ---: | ---: | ---: | --- |
| Official control | 1,187 | 78 | 0 | 0 µs | Normal |
| Logo trial | 1,187 | 241 | 0 | 0 µs | Update |
| Official recovery | 991 | 156 | 0 | 11 µs | Normal |

For a first marker at elapsed millisecond S, the nominal logger origin ranges from `creation − (S + 1) ms` through file creation. Each elapsed millisecond occupies 1,000 integer microseconds. The extra margin is the smallest symmetric expansion of each sample window needed to fit a single origin per transfer. The recovery has individually compatible samples whose clock intervals miss each other by 21 µs. This sensitivity test supplies no bound on logging delays, filesystem timestamp error or clock drift. A delayed counter update could also fit the observations.

Both the trial and recovery explicitly sampled 189,568 bytes, corresponding to 2,962 completed chunks. The trial then sampled 189,696 bytes at chunk 2,964 and continued to full length. This supports the proposed mapping of the changed span to the reply stream. It does not verify the data or ordering on the wire. The 36-byte capture limit retained the USB control header and setup fields but excluded the outbound payload. A future passive comparison of outbound bytes against the selected member could test this remaining host-side assumption. Even an exact match would leave flash contents and the CPU handoff unresolved.

In the logo trial the nominal MCC "Entering App Mode" window falls 35.397–44.396 ms after the last status. The mode request was pending from 16.661 to 516.455 ms. Both official runs show the same ordering. MCC's poll exit code 5 belongs to its own state machine. The device's last GETSTATUS reported state 7, with no later verdict captured.

### Passive outbound comparison

The [paired monitor](../tools/paired_usb_monitor.py) accepts `--compare-kle3 <reference.kle3>` only in the Update manifestation mode. Supply the same archive selected in MCC. It resolves the unique product 652 image from the manifest before starting the workers. An archive digest binds the report to that local reference. The monitor cannot see which file was selected in the MCC dialog.

The default USBPcap snapshot remains 36 bytes. The option increases the single-address snapshot to 100 bytes in memory. Under the [USBPcap 1.5 format](https://desowin.org/usbpcap/captureformat.html), this accommodates a 28-byte control header, 8 setup bytes and 64 bytes of outbound data. Other observers receive only the original prefix. The [comparison](../tools/dfu_download_comparison.py) checks the complete member in submission order, including the header and any short tail. It pairs the USB completions by transaction ID and requires initial idle, one busy/idle sequence per block, a zero-length download and manifestation. It makes no assumption about physical flash placement. Only comparison metadata goes into the stopped record. No submitted bytes, local paths or transaction IDs are logged.

For a separately authorized update session with the current hub port and USB address verified, the command forms are

```powershell
python -I -S tools/paired_usb_monitor.py --port $port --bus $bus --device $device --session $tag --mcc-clock --compare-kle3 $reference
python tools/paired_usb_report.py "out/paired-$tag" --compare-kle3 $reference
```

The first command is passive and requires the usual elevated monitor session. The second runs offline after capture, checks log digests and source identity, then checks a complete verdict against the status sequence. Raw bytes cannot be replayed. A result of `bytes_match: true` means the observed host submissions equal the local member. A complete `false` means they differ. A null result, capture failure or missing comparison leaves the question open. The monitor can detect gaps in the expected sequence but cannot rule out completely invisible traffic. No outcome proves flash contents, validation or execution.

The [corrected logo trial](logo-trial.md#physical-result-with-corrected-sums) exercised this option on hardware and matched the full selected member. Older 36-byte captures cannot be upgraded retrospectively.

### What follows the last status

The [Rust replay](../src/emulation/update_replay/validation_evidence.rs) checks the frames at the filtered USB address from the last status through port reconnection. Five sessions recorded an identifiable mode request, covering one official update, the logo pair and the RF05 repeat pair. Each shows exactly the submission and successful completion of that outbound request before reconnection. Its requested data length was zero. No separate read returned a validation verdict in that interval. The two RF08 repeat windows lack the required request identification and stay outside this count.

The test uses the USBHUB3 connection change as its cutoff. The first subsequent captured frames occur more than 300 ms later. Host completion timestamps can trail the hub disconnect, so their relative order cannot locate a CPU decision. The observation covers one USB address. It cannot see a disconnected processor, an exchange on a different address or a silent decision during the download.

### Direct application control

The [application experiment](../src/emulation/entry_observations/logo_usb.rs) starts two independent Unicorn instruments using build 746 and an in-memory copy checked against the original trial payload digest. It confirms the 99 differing startup bytes, advances each instrument by 370 scans, enumerates virtual USB and sends a MIDI identity inquiry. The 18-byte device descriptor, 215-byte configuration, eight port labels and 17-byte identity response match the [physical normal reference](../tests/fixtures/physical-usb.json) in both runs. The displays also match at the end.

This experiment begins at each application reset vector. It cannot show whether physical flash matched the file, which state the loader would have handed over or whether the real CPU reached the first instruction. A live application response tied to the attempt would establish execution. An explicit loader diagnosis tied to that attempt could establish rejection. The current captures contain neither.

## Offline reproduction

```powershell
python -m unittest -q tools.test_logo_transfer_comparison tools.test_usb_entry_repeat tools.test_mcc_progress_alignment tools.test_dfu_download_comparison tools.test_arturia_member_checks
python tools/logo_transfer_comparison.py
python tools/mcc_progress_alignment.py
./build.ps1 run --locked -- replay-update --captures out --output out/validation-study
./build.ps1 run --locked -- entry-observations --output out/validation-study
```

The Python archive comparison requires the two private archives and local status logs. The MCC replay requires the original Windows log creation times in `%LOCALAPPDATA%\KeyLab61Lab` and paired sessions under `out`. Set `$env:KEYLAB_REPLAY_PRIVATE='1'` to compare the full local replay with the portable counter report during tests. The Rust update replay also supports portable mode by omitting `--captures out`. Checks requiring the raw logs then report null. The direct boot uses the installed official package and recreates the existing test image in memory only.

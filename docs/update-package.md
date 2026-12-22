# KeyLab Essential mk3 update package study

## Scope and reproduction

The reference is the installed KeyLab Essential 61 mk3 1.2.1 update, build 746. [Arturia lists version 1.2.1 dated August 27, 2025](https://www.arturia.com/support/downloads-manuals/product/keylab-essential-61-mk3). The measurements below refer to the local files. The vendor page supplies release metadata only.

Run the following commands from the lab directory.

```powershell
.\build.ps1 run --locked -- package-audit
.\build.ps1 test --locked --test package_audit
```

The audit reads the supplied package and both independent ARM images embedded at build time. It writes [a JSON report](../out/package-audit.json) and prints it. It does not open a MIDI or USB device, persist a reconstructed archive, or export a custom update.

## Observed archive

The 49, 61 and 88 files in the local MIDI Control Center firmware folder are byte-identical. Each is a 581,399-byte ZIP with four stored entries. Its SHA-256 is `c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93`.

The first entry is a 591-byte `info.json`. It specifies the version string, date `2025_08_27`, vendor string `0x1C75`, method `dfu` and three image records. The product ID is a decimal string. Each record uses image number zero. The lab selects the 61 by product ID, independently of the outer filename.

| Member | Product ID | Data offset in ZIP | Last header byte |
| --- | --- | ---: | --- |
| `Kle3_fw_1__fw1_2_1_746__2025_08_27.bin` | 588 / 0x024C | 698 | 0x8D |
| `Kle3_fw_2__fw1_2_1_746__2025_08_27.bin` | 652 / 0x028C | 194178 | 0x4D |
| `Kle3_fw_3__fw1_2_1_746__2025_08_27.bin` | 716 / 0x02CC | 387658 | 0x0D |

Each member comprises 64 header bytes followed by 193,348 bytes of the same application. The common payload has SHA-256 `c083043225fb6bd7fb4db5bf160b740bf8da7618781d892bbb41ecd41d4927f9`. This gives three examples of model selection but only one distinct application for comparison.

### Member fields

Offsets are relative to the start of a binary member. The identified numeric fields use little-endian byte order. The [MiniLab comparison](community-firmware.md) explains the varying byte at 0x0A independently of the following constant byte.

| Offset | Bytes | Observed value or relationship |
| --- | ---: | --- |
| 0x00 | 2 | Vendor 0x1C75 |
| 0x02 | 2 | Product ID from the manifest |
| 0x04 | 2 | Zero, consistent with image number |
| 0x06 | 4 | Application byte count excluding the header |
| 0x0A | 1 | Application checksum, 0xD9 in 1.2.1. Loader enforcement unknown |
| 0x0B | 1 | 0x01 in every sample. OpenLab calls this the format byte on MiniLab 3 |
| 0x0C | 4 | Application base 0x08007800 |
| 0x10 | 4 | Declared limit 0x0803FFF7, erase semantics unknown |
| 0x14 | 43 | Zero in every member |
| 0x3F | 1 | Varies by member. The sum of all 64 header bytes is zero modulo 256 in these samples |
| 0x40 | 193348 | Application, starting with the stack and reset vectors |

Only offsets 0x02 and 0x3F differ. The audit preserves the opaque fields. The relationship above cannot establish which checks the updater or the bootloader performs.

### What the round trip proves

The [audit](../src/firmware/package_audit/mod.rs) parses the manifest and binary headers, checks all three payloads against the lab's verified build, re-encodes the headers, and writes four entries to an in-memory ZIP. It retains the original manifest bytes, timestamps and opaque header values. The ZIP writer calculates the offsets, lengths and ZIP CRCs.

The default ZIP writer reproduced every member but differed in 20 archive bytes. Applying the observed ZIP version 2.0, DOS creator and file attributes reproduced all 581,399 bytes. This is a reference serialization test. It provides no evidence that MIDI Control Center or the bootloader accepts modified applications, arbitrary versions or single-image packages. The method label alone does not specify a USB wire protocol.

## Why the current guest cannot run on hardware

| Check | Original application | Custom guest at the first audit |
| --- | --- | --- |
| Application length | 193,348 bytes | 9,435 bytes |
| Initial stack | 0x20024000 | 0x20024000 |
| Reset vector | 0x08008DC1 | 0x08007CE1 |
| NMI position | 0x0800839D | 0xAF00B580, instruction bytes |
| HardFault position | 0x0800839F | 0xDEFEDE00, instruction bytes |

The [virtual linker script](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/custom-firmware/memory.ld) defines two vector words. The stock image has a 48-word vector layout. Bytes at positions 2 through 47 of this guest fail the reference layout check. Its SVC instruction yields to Unicorn. Its [virtual mailbox](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/custom-firmware/src/board_layout.rs) begins at 0x40000000, where the stock model already observes a timer. Changing the file wrapper cannot replace startup code, clocks, interrupt handling, USB, panel scanning or LCD and LED drivers.

The reference application ends at 0x08036B44 exclusive. The emulator models persistent storage from 0x08037000 and user programs at 0x0803C800 through 0x0803DFFF. The declared limit extends across these regions. Treat the tail as unavailable until the real storage and erase boundaries are established. The update contains no image of the loader below 0x08007800. See the [firmware map](firmware-map.md) for the distinction between measured addresses and synthetic peripherals.

## Comparison across five official releases

The [Arturia 61-key catalog](https://www.arturia.com/support/downloads-manuals/product/keylab-essential-61-mk3) links to shared family downloads. A 49-key filename can contain the 61-key member. Identify it by the manifest and the matching member product ID. All fifteen members have an image index of zero. Within each archive all three applications are identical. The five releases contain five different applications.

Run `python tools/stock_history.py --fetch` once to cache the five published archives under ignored `out/stock-history/`. Repeat without the flag to work offline. Run `python -m unittest tools.test_stock_history` against that cache. The [report](../out/stock-history.json) records full source URLs and SHA-256 fingerprints. A mismatch stops the comparison. These fingerprints identify the sampled downloads. The tool never executes the historical images and does not relax the build 746 checks in the emulator.

| Version | Application bytes | Exclusive end | Last page at 2 KiB | Opaque field 0x0A |
|---|---:|---|---:|---|
| 1.0.9 | 189,424 | 0x08035BF0 | 107 | 0x0114 |
| 1.0.17 | 191,708 | 0x080364DC | 108 | 0x0128 |
| 1.1.6 | 192,808 | 0x08036928 | 109 | 0x0190 |
| 1.1.9 | 193,240 | 0x08036AD8 | 109 | 0x01C8 |
| 1.2.1 | 193,348 | 0x08036B44 | 109 | 0x01D9 |

The local MIDI Control Center resource `Resources/Keylab3_Essential.json` associates the 61-key SKU with product 652 in normal and update mode, the `*.kle3` file filter and a model-specific update handler. This identifies the target. The resource provides no page ranges or erase guarantees. No updater parameters are reproduced here.

Each application starts at 0x08007800 and has an initial stack of 0x20024000. Every header contains 0x0803FFF7 as the upper field. The 30 KiB before the start are absent from the images. Neither their contents nor their protection are established. The upper field is constant despite the varying application lengths. Its relationship to erase operations is unknown. The field at 0x0A varies with application contents in the sampled releases.

None of the members has the signature and length marker of a [standard USB DFU file suffix](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=41). The ZIP file, the member format and the actual data sent by MCC are three separate questions. This archive comparison predates the [official reinstall trace](#official-121-reinstallation).

### Observations at offsets 0x0A and 0x0B

The historical `opaque_0a` column treats these two bytes as a little-endian integer for display. The [Ghidra catalog](../tools/ghidra/Kle3Catalog.java) preserves the raw pair separately. The [combined report](../out/ghidra/reset-evidence.json) compares these bytes with the build number in all three member filenames and the USB revision in the common application.

| Release | Raw bytes in file order | Filename build | USB bcdDevice | Exact occurrences in application | At even offsets |
|---|---|---:|---|---:|---:|
| 1.0.9 | 14 01 | 722 | 0x1009 | 4 | 1 |
| 1.0.17 | 28 01 | 552 | 0x1011 | 77 | 0 |
| 1.1.6 | 90 01 | 637 | 0x1106 | 28 | 0 |
| 1.1.9 | C8 01 | 695 | 0x1109 | 11 | 3 |
| 1.2.1 | D9 01 | 746 | 0x1201 | 6 | 0 |

Within each release the pair is identical for 49, 61 and 88 keys. The fifteen members supply only five distinct applications. In neither byte order does the pair directly equal the filename build or the raw USB revision. The changing byte increases across these five samples, while the filename build decreases between the first two. There is no evidence for a monotonic version requirement. All sampled major versions are 1, so the constant byte alone cannot identify a major version or a format revision.

Occurrences count all matching adjacent bytes from the initial stack vector to the last application byte, including code and data. In 1.2.1 all six matches start at odd offsets. This rules out an exact aligned halfword copy within that file. It says nothing about values constructed at runtime, data outside the application or a loader check. Both USB captures concern the same official 1.2.1 release and omit outbound payloads. There is no observation of a device response to different values of these bytes.

Open [KLE3-Header0A.gpr](../out/ghidra/KLE3-Header0A.gpr) alongside its matching project directory. For the 61-key member, the labels are `Opaque0A_652` and `Opaque0B_652`. Ghidra uses ZIP offsets in this project. Recreate it once with `pwsh -NoProfile -File tools/Invoke-Kle3Catalog.ps1 -SaveProject -ProjectName KLE3-Header0A`. For a repeatable check use the commands under [Independent end of initialized data](#independent-end-of-initialized-data).

## Ghidra catalog of official packages

Run `pwsh -NoProfile -File tools/Invoke-Kle3Catalog.ps1` with the five cached files. This refreshes the fingerprint checks and imports each archive as raw data at file offset zero. Use `-SaveProject` once to create [KLE3-Catalog.gpr](../out/ghidra/KLE3-Catalog.gpr). Keep the adjacent project directory. Subsequent checks use disposable projects. Run `python -m unittest tools.test_kle3_catalog tools.test_stock_history tools.test_usb_descriptors` to compare the Ghidra results with Python's ZIP reader and both physical USB snapshots.

The [Ghidra script](../tools/ghidra/Kle3Catalog.java) maps the four local entries, all four central directory records and the end record. In all five archives these regions cover every byte, including filenames. There are no gaps, extra fields, ZIP comments, appended bytes or separate loader entries. This accounts for the container only. It cannot exclude information embedded inside the member data or establish which checks run on the device.

The [1.2.1 map](../out/ghidra/catalog/1.2.1.json) places the 61-key application at file offset 194242. Ghidra bookmarks `NormalConfig61` and `Device61` point to offsets 382890 and 383154. These are offsets within the ZIP. The following table uses offsets relative to the start of each application instead.

| Release | Normal configuration offset | Device descriptor offset | Raw bcdDevice |
|---|---:|---:|---|
| 1.0.9 | 184728 | 184992 | 0x1009 |
| 1.0.17 | 187012 | 187276 | 0x1011 |
| 1.1.6 | 188112 | 188376 | 0x1106 |
| 1.1.9 | 188544 | 188808 | 0x1109 |
| 1.2.1 | 188648 | 188912 | 0x1201 |

All fifteen applications contain the exact 215-byte normal configuration once. All contain a device descriptor with the 61-key product ID, including images whose member product IDs select the 49 or 88. Only the 1.2.1 images match all 18 bytes of the captured normal device descriptor. The older images differ at the revision field. An embedded descriptor alone cannot select the correct member. Use the manifest and matching member product ID for that comparison.

The update-mode device descriptor and 27-byte configuration occur zero times as exact byte sequences. This result is consistent with a separate update environment. Descriptors can also be assembled at runtime. It does not locate the bootloader, identify its version or show whether a third-party image will start.

## Local MCC compatibility check

With the private emulator report available on Windows, run `python tools/mcc_compatibility.py` in the lab directory. The script compares the 61-key MCC profile with the two saved USB snapshots and the simulated application. It writes `out/mcc-compatibility.json`. It never opens a device or launches the updater.

| Profile | USB ID | MIDI streaming | DFU |
|---|---|---|---|
| Original application capture | 1C75:028C | Yes | Yes |
| Original update capture | 1C75:028C | No | Yes |
| Private simulated application | 1209:0001 | Yes | No |

The Windows executable for MCC 1.23.1.152 imports WinMM MIDI input and output functions. Static imports cannot identify the actual transfer sequence. The update capture has no MIDI streaming interface. The simulated application's different identity matters after startup. It says nothing about whether the loader will accept the file. Re-entry into the original updater independently of a running application remains an open hardware question.

The local MCC user guide, section 6.1, describes installing an offered update. It provides no authoring or preflight procedure for third-party images. The lab's reference ZIP comparison checks an unmodified official application in memory only. Changing the filename extension of the ELF cannot produce a valid MCC update.

## Ghidra cross-check

The local installation is Ghidra 12.2 with a private Temurin 25 runtime under `%LOCALAPPDATA%\Programs\KeyLab-Analysis`. The Start menu entry is **Ghidra 12.2 (KeyLab)**. The saved project under `out/ghidra/SMALL-WarmStart.gpr` contains the lab ELF. Keep the adjacent `SMALL-WarmStart.rep` directory with the project file. Open it with File > Open Project.

Run `pwsh -NoProfile -File tools/Invoke-GhidraAudit.ps1` after building the diagnostic ELF and reports. This check uses temporary read-only imports and leaves the saved project alone. It checks the input SHA-256 values, compares the stack and reset vector with the package audit, verifies decoding at Reset, SysTick and IRQ8, and checks that Ghidra has no mapping in the 30 KiB prefix. The ARM importer reported unsupported DWARF register expressions for the Rust runtime. Do not rely on reconstructed local variables. The load addresses and vector checks use memory and instructions directly. The separate build check covers physical load addresses, including initialized RAM data.

For the two Windows files the check skips automatic analysis and lists only standard transport imports. It never runs either input. The local reports show the following.

| Observation | Limit |
|---|---|
| MCC 1.23.1.152 is a 64-bit executable with WinMM MIDI input, output and DeviceIoControl imports. | Imports alone cannot attribute a call to an update. |
| The 32-bit updater helper imports DeviceIoControl. No direct WinMM MIDI calls appeared in the filtered imports. | This does not identify the helper used by this keyboard. Dynamic library loading remains possible. |
| The 1.7.0.0 Arturia driver installs the USB parent and a separate MIDI streaming service for the 61-key device. Its USB INF associates the model with DFUProtocol 2. | The setting agrees numerically with the captured protocol field. It provides no package-authoring rules or flash protection status. |

The Ghidra checks are static. The installed updater and these descriptors do not establish a valid independent image format, loader validation sequence or erase boundary.

### Update messages in the local MCC executable

Run `pwsh -NoProfile -File tools/Invoke-Kle3Catalog.ps1 -IncludeMccStatus` to regenerate the [message report](../out/ghidra/mcc-status.json). The [script](../tools/ghidra/MccStatus.java) only accepts the observed 1.23.1.152 executable fingerprint. It imports the file temporarily, finds 26 selected status and model text prefixes, decodes direct address loads in Ghidra and groups them by Windows x64 runtime function range. It never executes the updater.

The initial general analysis reached 210 seconds before finishing. It identified the groups concerning reboot instructions and DFU failures. The targeted scan completed independently and found direct references to all 24 prefixes. The two additional groups concern bootloader detection and completed programming. Separate references mention an unknown manifest product ID, checking upgrade success and reboot verification.

One runtime range references both the success dialog title and a request to reboot manually. Another distinguishes failure to load a file into device memory from failure to start firmware. A range can contain mutually exclusive branches. The report provides no execution order or evidence that a particular branch ran for this model. MCC supports other products. None of these observations proves that a successful progress dialog verifies a booted application.

For the 61-key unit, the existing normal and update captures have the same VID and PID. A return of that pair alone is ambiguous. A new observation of the specific running application after restart would provide separate evidence of startup. The subsequent physical trial is documented below.

### Host manifest handling

In MCC 1.23.1.152 the routine referencing the unknown-product error also directly references `info.json`, `method`, `images`, `image_num`, `file_name` and `productid`. The DFU dispatch routine linked to the shared updater calls this routine directly. A static path leads from that call to the call associated with DFU initialization. No path in this range led from the initialization call back to the manifest call. See [MCC observations](../out/ghidra/mcc-status.json).

This identifies a host-side diagnostic that can occur before communication with the loader. It does not establish that every path performs the same checks. No direct references to `date`, `version_number` or `vendorid` were found by this scan in that one routine. They might be handled elsewhere. The inferred paths treat calls as returning and exclude exception handling and unresolved indirect calls. These observations describe the manifest and leave the validation of the binary member unresolved.

The follow-up scan included two more file diagnostics. Every decoded path from the dispatch entry to the identified DFU initialization call passes through a call to the manifest routine. Inside the latter, all decoded paths to the unknown-product diagnostic include references to `info.json`, `method`, `images` and `productid`. A literal reference cannot establish how its value is validated.

The same manifest routine references the title “Invalid Firmware File”. A decoded path links the unknown-product message to that title. Other decoded paths reach the title without referencing the unknown-product message. The title alone cannot identify the cause. The file-format prompt is in a separate runtime range. No observed message establishes whether the device consumes the bytes at 0x0A or 0x0B.

### What the KeyLab host can observe after programming

The same `-IncludeMccStatus` run produces the `startup_observations` section of [mcc-status.json](../out/ghidra/mcc-status.json). With the private simulation report available it also refreshes [mcc-compatibility.json](../out/mcc-compatibility.json). The [startup analysis](../tools/ghidra/MccStartup.java) uses the Windows x64 runtime function table and MSVC class information from MCC 1.23.1.152. It decodes selected host routines with Ghidra and follows direct branches within each range. It assumes calls may return and cannot resolve indirect calls, asynchronous notifications, exception paths or actual runtime values.

| Observation | Interpretation for the 61-key model |
|---|---|
| The local profile for `keylab-essential-61-mk3` names the `mfreak` updater. The host associates that name with `MFreakDevManager`, which creates `MFreakFWUpdater`. | The handler is shared. Its name alone does not establish identical behavior across products. |
| The branch referring to a unit that has not rebooted belongs to `MBruteFWUpdater`. | This message is insufficient evidence of a KeyLab reboot check. |
| In the host routine containing the success title, a direct call to the routine reporting revision errors can precede the programming call. After that call returns, a path reaches the success title and no path in this range returns to that revision call. | The identified call cannot establish a post-programming version read. A different routine or callback could still perform one. Static paths do not prove which dialog the KeyLab receives. |
| The shared updater can reach the upgrade-check message after a call into DFU handling. The message and a loop with an initial counter of 180 are conditional. The routine has no direct call to the identified revision routine. | The counter is an initial value in the host, with no measured duration or device-side meaning. |

The manager compares a ten-character string against `MicroFreak` and `microfreak`. The resulting option passes through the updater constructor to the condition governing the wait. Neither the public profile name `KeyLab Essential Mk3` nor the 61-key SKU matches these literals. The profile's manual reboot message is empty. The actual string supplied at runtime was not observed, so whether this unit entered that wait remains unconfirmed.

The original normal → update → normal USB captures document a mode change without an installation. There was no device response to a custom image in that session. An MCC result, the loader's decision on the image and execution of the application are separate observations. A loader log or a supported format specification would be needed to interpret rejection. A fresh application-specific response after reset would provide independent evidence of startup. The current captures and archives cannot establish either the custom image's acceptance or the protection of the loader during erase.

## Official 1.2.1 reinstallation

The owner clicked Install in MCC on the physical 61-key unit and reported success and an automatic restart. The official 1.2.1 copies in the MCC cache, Downloads and the backup matched the pinned archive hash. The [UCX monitor](../tools/keylab_ucx.py) recorded header metadata for the selected controller and port chain. The monitor opened no device handle and saved no firmware content. A separate hub reader verified the 18-byte device descriptor and configuration before the update, in update mode and on return to normal mode.

| Measurement from Windows UCX | Result |
|---|---:|
| Interface control submissions paired with completions | 9,074 |
| First submission to last completion | 29.847480 s |
| Successful nonempty transfers to the keyboard | 3,022 × 64 bytes and 1 × 4 bytes |
| Total successful nonempty bytes to the keyboard | 193,412 |
| Bytes in the selected archive member | 193,412 |
| Application bytes in that member | 193,348 |
| Disconnect to reconnect | 274.438 ms |
| Last control completion to first complete 215-byte normal configuration | 426.945 ms |
| Lost events or real-time buffers reported by ETW | 0 |

The 64-byte difference is consistent with transfer of one complete member. All three model members have this length. Length alone cannot identify the selected model or prove header contents, byte order on the wire, flash destination or which bytes the loader checks. Keep these USB measurements separate from the simulated flash writes in the RAM rehearsal.

The only nonzero completion status was `0xC0000011` on the final zero-length outbound request, 27.236 ms before disconnect. Its cause is unknown. It coexisted with successful startup in this trial. Device and configuration bytes matched the pre-update capture after reconnect. UCX timestamps describe Windows events. The trace has no firmware payloads, device status response contents, process attribution or proof of which checks MCC made after restarting.

Run `python tools/ucx_report.py out/ucx-55cb5339e615 --catalog out/ghidra/catalog/1.2.1.json` from the lab to reproduce the [local summary](../out/ucx-55cb5339e615/report.json) without a device. The [offline reader](../tools/ucx_report.py) pairs adjacent interface events using time, stage, direction, request and length. It rejects missing pairs, reported event loss and unexpected connection sequences. The raw capture is ignored by Git. Run `python -m unittest tools.test_keylab_ucx` for the synthetic checks.

This is one known successful official update. Custom firmware acceptance and protection of the preceding flash region remain unknown.

### Independent check of the 64-byte boundary

The [Ghidra catalog script](../tools/ghidra/Kle3Catalog.java) now scans every possible byte position inside each stored binary without using the member's reported length or a fixed prefix size to find the vector table. It uses the observed stock stack value, application base, and 48-word ARM layout. Reset, NMI and HardFault must be Thumb targets within the application beyond the table. Remaining entries must be zero or valid in-range Thumb targets. Each of the fifteen members has three candidate stack values but only one qualifying table. All fifteen start 64 bytes from the member's first byte. The extent from that table to the member end agrees with the size field. The check then verifies the known application fingerprint.

Open [KLE3-Vectors.gpr](../out/ghidra/KLE3-Vectors.gpr) with its adjacent project directory. The new bookmarks include the application length, base, declared limit and reset target for each product. The original catalog is unchanged. To save another copy, use `-SaveProject -ProjectName` with an unused name. Omit both options to refresh reports with temporary imports.

### USB measurements versus RAM

The [sanitized fixture](../tests/fixtures/stock-ucx-1.2.1.json) records ordered runs of transfer sizes, timing statistics, archive identity and the independent Ghidra result. Run `python -m unittest tools.test_keylab_ucx tools.test_kle3_catalog` to reproduce the comparison when the local capture and catalog are present. The [Rust check](../src/firmware/package_audit/stock_capture.rs) uses the fixture offline with the verified 1.2.1 payload. See `official_usb_comparison` in [the RAM rehearsal](../out/private-usb/rehearse-install.json).

| Measurement | Observed USB | Stock RAM experiment |
|---|---:|---:|
| Nonempty successful outbound transfers or modeled chunks | 3,023 | 3,022 |
| Total bytes | 193,412 | 193,348 |
| Last transfer or chunk | 4 bytes | 4 bytes |

Setting aside one leading 64-byte transfer makes every remaining size agree in order with the modeled application. There are 3,022 consecutive full-size transfers, so length alone cannot distinguish which one accounts for the extra bytes. Moving the short block to the middle preserves the total and fails the regression test. The RAM model keeps the archive prefix outside the modeled flash writes.

The first two nonempty outbound completions were 2,121,039 microseconds apart. One inbound transaction within that interval took 2,115,023 microseconds. The remaining 3,021 gaps ranged from 8,234 to 9,763 microseconds with a median of 9,000. The long interval distinguishes the beginning of this run. It does not establish what caused the delay. USB header timestamps cannot distinguish a device-side operation from host or driver scheduling. No delay or erase rule was added to the emulator based on this single sample.

The only observed outcome is successful startup after the official update. The capture has no status payloads or trace of the previously unsuccessful custom boot. Neither the archive boundary nor the host timings establish which fields the loader validates, whether an independent application is acceptable, or which flash pages it erases.

### Follow-up status capture

The original official reinstall trace recorded USB completion metadata. The following two calibration sessions had no installation. Both Windows UCX partial and full data tracing recorded the 27-byte update configuration reads as header events. Neither session received the data-bearing control completions required by the status reader. Both stopped cleanly. The separate hub reader verified the normal 215-byte configuration again.

USBPcap 1.5.4.0 was installed locally with valid Windows signatures. After the Windows 11 restart the driver was running. A device-filtered calibration observed the beginning of the real MIDI identity reply in normal mode. The separate descriptor reader verified the 27-byte MCU Flash configuration on the same physical port in update mode. A language descriptor read via the hub was not visible to this filter.

Recheck the current USB bus and address against the verified port after every reconnect. The [reader](../tools/keylab_status.py) restricts the live source to one address with a 36-byte snapshot in [USBPcap control format](https://desowin.org/usbpcap/captureformat.html). This covers setup fields and short status replies, excluding outbound firmware data. A live session can use an initial GETSTATE response on the preverified update device for calibration. Reading stdin still requires a language-list response. Only the status records and monitor diagnostics are saved. The [offline report](../tools/keylab_status_report.py) checks decoding, reply counts and timing against the log. It cannot detect a whole request and response pair missing from the input.

### Second official 1.2.1 reinstall

The [USBPcap status summary](../tests/fixtures/stock-status-1.2.1.json) comes from a different installation than the UCX timing trace. MCC used the same local release. The owner reported success in MCC and an automatic restart. After the capture stopped, the hub reader verified the saved normal device descriptor and all 215 bytes of the normal configuration on the original port.

| Reply | Count | Reported state | Status code | Poll interval in ms |
|---|---:|---:|---:|---:|
| GETSTATE | 1 | 2 | — | — |
| GETSTATUS | 3,023 | 4 | 0 | 0 |
| GETSTATUS | 3,023 | 5 | 0 | 0 |
| GETSTATUS | 1 | 7 | 0 | 1 |

The two middle rows alternated in order. The 3,023 pairs agree in count with successful nonempty outbound transfers in the earlier run. There is no shared clock or packet identifier across runs. The [RAM comparison](../src/firmware/package_audit/stock_capture.rs) checks this count separately from the 3,022 stock application chunks. It keeps the same simulated memory layout.

The first GETSTATUS occupied 2,113,993 µs, within 1,030 µs of the longest inbound transaction in the UCX trace. Median GETSTATUS duration was 2,938 µs. The long interval occurred while awaiting the first reply. That reply advertised zero milliseconds of additional waiting. The timing identifies neither an erase operation nor a validation step.

The last successful GETSTATUS returned state 7. The later appearance of the normal descriptors and the owner's observation provide separate evidence of startup. No recorded status reply identifies the flash geometry, protected range or custom-image acceptance policy. No custom image was sent.

Run `python tools/keylab_status_report.py out/status-ad3c5f55205b/events.jsonl` on the capture host to regenerate the summary. Run `python -m unittest tools.test_keylab_status` to compare it with the fixture. The tests also exercise missing replies, inconsistent status fields and reordered states. In the emulator see `official_usb_comparison.independent_status_comparison` in the rehearsal report.

### Independent end of initialized data

Run `pwsh -NoProfile -File tools/Invoke-Kle3Catalog.ps1 -IncludeResetExtent -IncludeMccStatus` with the pinned local cache. Then run `python tools/reset_evidence.py` on the capture host. The [combined report](../out/ghidra/reset-evidence.json) requires both local traces and the diagnostic ELF. It includes no firmware bytes.

The [Cortex check](../tools/ghidra/Kle3ResetExtent.java) imports each ZIP read-only. It uses the directory offsets to bound each member. A stack/reset pair and SCB literals provide a candidate mapping. Ghidra decodes the Thumb reset call, vector relocation, three literal loads and word-copy loop. The code checks the source, RAM bounds, copy direction and step. Only after that does it compare the calculated extent with the reported length, base and vector position. The reference selection and earlier catalog still require known official packages.

| Version | Initializer in flash | Bytes copied to RAM | End exclusive | Bytes before application |
|---|---|---:|---|---:|
| 1.0.9 | 0x0803458C | 5,732 | 0x08035BF0 | 64 |
| 1.0.17 | 0x08034E78 | 5,732 | 0x080364DC | 64 |
| 1.1.6 | 0x080352C4 | 5,732 | 0x08036928 | 64 |
| 1.1.9 | 0x08035474 | 5,732 | 0x08036AD8 | 64 |
| 1.2.1 | 0x080354DC | 5,736 | 0x08036B44 | 64 |

All 15 members end exactly at the end of the initializer read by their reset routine. Each relocation uses 0x08007800. This explains the file's application extent without using the header length to calculate it. The field at 0x10 exceeds every measured end. The reset path cannot tell us whether the loader uses that field or how it handles the prefix. Three models share the same application in each release.

Across installations the type and length of all 6,048 successful inbound status replies agree in order. The first GETSTATUS took 2,115,023 µs in UCX and 2,113,993 µs in USBPcap. Every later GETSTATUS took at most 4,127 µs and 3,830 µs respectively. UCX recorded 64 bytes more outbound than the 1.2.1 extent derived from reset. Neither capture records outbound content. The comparison cannot attribute individual bytes to physical flash addresses.

The private SMALL ELF also places its initialized RAM segment last. It spans 2,188 file bytes from 0x0800BD8C to 0x0800C618 exclusive, for RAM at 0x20000004. The complete flat image matches the emulator audit. This establishes a compatible layout property only. The physical device has received no SMALL image in these sessions.

## Display trial and official recovery

The owner used MCC on the 61-key unit for one experimental RackForge 0.0.1 attempt, then restored official 1.2.1. **The diagnostic failed to produce an observed application boot. Do not reuse that archive.** This trial used a 12,052-byte ARM application with a fixed bank display, private lab USB identity and no keyboard scanning, note generation or LED output. The full SMALL application was not installed. The lab selected a zero value for the undocumented variable byte at 0x0A and retained the observed 0x01 at 0x0B. The trial provides no evidence about which field, if any, caused the outcome.

| Observation | Display 0.0.1 | Official recovery 1.2.1 |
|---|---:|---:|
| Total status and state replies | 382 | 6,048 |
| Successful GETSTATUS replies | 381 | 6,047 |
| First GETSTATUS duration in µs | 157,776 | 2,115,347 |
| Final GETSTATUS bytes | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| Same-port configuration after transfer | 27 bytes, MCU Flash | 215 bytes, normal MIDI |

MCC displayed a device-open error after the trial. That generic message does not establish another process owned the device. The owner confirmed update mode. A separate hub query matched the update descriptor, with no confirmed application response. After official recovery the owner confirmed startup and Windows reported the MIDI, DINTHRU, MCU/HUI and ALV ports in good standing. Both captures ended cleanly.

The same final status occurred with different outcomes. The traces exclude outbound application content and give no evidence of which bytes were written, whether control reached reset or why the application did not appear. This recovery demonstrated a working update interface on one occasion. It does not establish loader protection or guarantee future recovery. See [trial summary](../out/bank-display/trial.json). Run `python tools/bank_display_trial.py` to verify the saved archive and both logs offline. The script never writes an installation package.

## Second display trial

On 2026-12-20 the owner tried the 12,068-byte display diagnostic 0.0.2 through MCC. The USB timing change described below left the observed outcome unchanged. Both diagnostics produced 190 alternating busy/idle pairs, then the same terminal reply as both official recoveries. MCC displayed the same device-open error and a separate same-port check found the 27-byte MCU Flash configuration. Whether the LCD briefly showed RF / FLASH remains unknown. After the second official 1.2.1 recovery, the 215-byte configuration returned and Windows reported MIDI, DINTHRU, MCU/HUI and ALV in good standing. **Do not repeat either failed diagnostic.**

| Measurement | 0.0.1 | First recovery | 0.0.2 | Second recovery |
|---|---:|---:|---:|---:|
| State and status replies | 382 | 6,048 | 382 | 6,048 |
| First status duration, µs | 157,776 | 2,115,347 | 157,179 | 2,115,243 |
| Final status to next observed USB language reply, µs | 967,125 | 1,027,160 | 966,131 | 1,014,107 |

These intervals include host activity. They cannot establish application run time. The [portable fixture](../tests/fixtures/display-trials.json) retains package and trace hashes plus the separately observed modes. The audit uses both archived packages and all four private logs.

## Reset and USB attachment on the display diagnostic

The [Ghidra script](../tools/ghidra/ResetComparison.java) pins the original 61-key application and both lab ELFs by hash. It decodes the Thumb reset paths, literal pools and calls. The [Unicorn comparison](../src/emulation/native_lcd/reset_comparison.rs) starts at each application vector with both stack selections, both interrupt masks and two SRAM fill patterns. All 24 runs reached the expected checkpoint with every byte of modeled SRAM accounted for. Each reserved the first RAM word, used a stack top of `0x20024000` and installed VTOR at `0x08007800`.

| Image | Reset vector | Runtime checkpoint | Data copied | BSS cleared |
|---|---|---|---:|---:|
| Official 1.2.1 | `0x08008DC1` | `0x0802EA74` | 5,736 | 48,024 |
| Display 0.0.1 and 0.0.2 | `0x08007AB5` | `0x080078C0` | 4 | 92 |

The original keeps the incoming stack selection and interrupt mask at that checkpoint. Both lab images explicitly select MSP and mask interrupts during early initialization. With synthetic peripheral readiness, the original still reflected the two tested incoming masks at USB attachment. The actual bootloader handoff is unknown.

After enabling the USB pull-up, 0.0.1 kept interrupts masked for a full LCD redraw of 1,048 SPI bytes. Display 0.0.2 enables interrupts after configuring EP0 and IRQ8 and before raising the pull-up. In six emulator runs a USB reset and an eight-byte device descriptor read interrupted that redraw after 1, 524 or 1,047 SPI bytes. Each resumed with an identical display trace and passed a subsequent enumeration. This measures instruction order, without assuming a physical SPI rate or host deadline. It cannot establish whether the loader ever transferred control to the application.

For local reproduction, keep the archived 0.0.1 files in `out/bank-display`. The display test exports only to `out/bank-display-candidate`. With the lab LLVM environment and pinned private inputs available, run these commands in a fresh PowerShell session.

```powershell
$env:RF_BANK_DISPLAY = '1'
pwsh -NoProfile -File build.ps1 test --locked --features private-usb-test --lib verify_bank_display_image -- --ignored
pwsh -NoProfile -File tools/Compare-ArmReset.ps1 -IncludeCandidate
pwsh -NoProfile -File build.ps1 test --locked --features private-usb-test --lib compare_preserved_reset -- --ignored
Remove-Item Env:RF_BANK_DISPLAY
```

The [local comparison report](../out/ghidra/arm-reset/comparison.json) records these application-only tests separately from device observations.

## ELF load ranges

Explicit program headers in [the linker script](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/startup-probe/memory.ld) exclude ELF metadata. Older ELF builds exposed a read-only 276-byte load segment at 0x08000000 even though the flat binary omitted those bytes. This was a discrepancy between two artifact formats. No loader was observed processing either file.

The [build check](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/build_support/elf.rs) now requires every file-backed load segment to match the contiguous flat image byte for byte, including the RAM initializer at its flash load address. It validates the reset entry, memory bounds and the RAM-only zero-fill segment separately. The private build occupies [0x08007800, 0x0800C618). The 19,992-byte diagnostic image includes explicit initialization of sleep and interrupt priority fields. Run `cargo test --locked --test elf_layout` with either build profile. The new `native_guest.elf_load_check` report describes only the ELF and cannot constrain a physical erase performed by a separate updater.

## Protection of the preceding region

For the candidate STM32G0B1, [RM0444 §3.5.3](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32-bit-mcus-stmicroelectronics.pdf#page=90) describes hardware write protection (WRP) in physical pages. Under the 2 KiB hypothesis, the region before the application spans logical pages 0 through 14 inclusive. The application starts at page 15. A 4 KiB erase would share the first application page with 2 KiB of the preceding region.

The `write_protection_model` in each known simulated bank profile compares protection of the full prefix with a missing last page, an extra page and, when present, a different physical bank. The last case covers zero prefix pages. On a swapped dual-bank profile the prefix is in the second physical bank. The `protected_pages_unchanged` flag in the layout checks the effect of one hypothetical page selection only. Actual WRP status stays null even if every synthetic check passes.

Before a hardware trial, establish which physical bank holds the loader, whether its entire region stays protected during an update, what happens to boot metadata, where erase operations end, and whether DFU entry survives a missing application. An Arturia service record or supported read-only diagnostic could provide this evidence. A report read by a newly installed application arrives too late to protect the first installation. Do not change option bytes to find out.

## Acceptance evidence

The audit reports the original package, virtual guest and native image separately. Its checks are local build 746 consistency tests. A match with the stock member selection, stack, Thumb reset entry and 48-slot vector layout cannot establish how MIDI Control Center or the loader will handle a different application. The default native image uses placeholder USB IDs. The separate private test feature exercises attachment in the emulator.

The stock payload ends at 0x08036B44 exclusive, 1,212 bytes before the virtual storage boundary. Rounding its end to the [observed application page stride](board-profile.md#storage-geometry-from-the-original-application) gives 0x08037000. The default independent image ends at 0x0800C254 and rounds to 0x0800C800. The header limit extends into user storage. The simulator rejects a proposed erase that crosses the storage boundary even if it lies below the header limit. The target's actual erase extent cannot be determined from that field.

No loader code or record of the owner's previous modified installation was available for this comparison. The initial descriptor-only session established normal enumeration after exiting update mode without a write. The owner's earlier report of an update completing followed by a failed boot is a separate observation. Neither event tests this build on the device.

## What an attempted update could establish

The captured update descriptor advertises both directions of transfer, automatic detach and no manifestation tolerance under [DFU table 4.2](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=13). These flags describe the transport. They disclose neither readable addresses nor a bank map. Only MCC performed the official update during the later capture. The observed Arturia product selects the stock member. The [private application identity](usb-identity.md) would only appear after application startup.

| Observation | Inference supported |
|---|---|
| MCC reports completion | The host reported success. Application execution and bank layout remain unknown. |
| Update interface returns or the keyboard stays dark | Several causes remain possible, including missing handoff, an early fault or failed peripherals. |
| The diagnostic LCD renders | The application reached the display code. Its bank interpretation depends on the candidate MCU model. |
| The private device descriptors and bank string match | The application reached enumeration. Its reported bank layout still needs confirmation against the board revision. |

Even success would cover one image and one unit. It would leave the loader's general acceptance rules and erase policy open.

## Recovery coverage in RAM

The separate `recovery_coverage` section of `rehearse-install` replays the original 61-key application after each simulated page erase and each block write, including the final block. Under a 2 KiB page assumption, the private test image exercises 10 erases and 313 writes. The default exercises 10 erases and 298 writes. Each checkpoint starts its own recovery from a copy of the interrupted model. All reconstructed bytes match the baseline when erases remain confined to the application and the updater can run again.

Two negative controls deliberately erase one extra synthetic page, first at 0x08007000 and separately at 0x08037000. In each case the stock application matches after replay but 2,048 bytes outside it remain lost. These are hypothetical faults. There is no evidence that the device erases either page during updates. The contents of the preceding page and the availability of DFU after failure remain unknown. The reference archive contains no loader image.

## Next evidence needed

The [USB comparison](hardware-validation.md#normal-and-update-mode-on-the-same-unit) confirms that the 61-key unit advertises the manifest product ID in both modes. The update interface is named MCU Flash. The [USB DFU specification](https://www.usb.org/sites/default/files/DFU_1.1.pdf#page=14) defines wTransferSize as a maximum transaction payload. Its observed value of 64 gives no evidence about flash page size, header processing or permitted address ranges. The descriptor-only session exercised entry and exit without installing an image.

The [board profile and reset experiment](board-profile.md) now cover the first offline checks in steps 1 and 2. The separate startup probe has no drivers and stays outside the package.

1. Identify the actual MCU and board revision independently of the emulator's CPU model. Confirm memory, vector relocation and boot handoff.
2. Keep a separate hardware target and linker script. Validate the complete vector table, reset initialization and storage exclusions offline before adding board drivers. Keep the virtual target for regression tests.
3. Establish the updater's documented acceptance rules and preserve the user's settings and programs. The lab has no evidence of a custom-image installation path.
4. Establish a recovery plan for this specific unit. [Arturia's MCC guide](https://support.arturia.com/hc/en-us/articles/4405748009362-MIDI-Control-Center-MCC-Firmware-Update) documents manual installation of official firmware and entry to bootloader mode with contextual buttons 3 and 4 at power-up. The owner completed an official reinstallation and observed an automatic restart. Recovery from a failed write or damaged loader remains unverified.

The offline audit and rehearsal never open a hardware device.

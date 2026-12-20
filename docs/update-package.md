# KeyLab Essential mk3 update package study

## Scope and reproduction

The reference is the installed KeyLab Essential 61 mk3 1.2.1 update, build 746. [Arturia lists version 1.2.1 dated August 27, 2025](https://www.arturia.com/support/downloads-manuals/product/keylab-essential-61-mk3). The measurements below refer to the local files. The vendor page supplies release metadata only.

Run the following commands from the lab directory.

```powershell
.\build.ps1 run --locked -- package-audit
.\build.ps1 test --locked --test package_audit
```

The audit reads the installed package and the virtual ARM image embedded at build time. It writes [a JSON report](../out/package-audit.json) and prints it. It does not open a MIDI or USB device, persist a reconstructed archive, or export a custom update.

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

Offsets are relative to the start of a binary member. Multi-byte values in the observed header are little-endian.

| Offset | Bytes | Observed value or relationship |
| --- | ---: | --- |
| 0x00 | 2 | Vendor 0x1C75 |
| 0x02 | 2 | Product ID from the manifest |
| 0x04 | 2 | Zero, consistent with image number |
| 0x06 | 4 | Application byte count excluding the header |
| 0x0A | 2 | 0x01D9, purpose unknown |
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

The [virtual linker script](../custom-firmware/memory.ld) defines two vector words. The stock image has a 48-word vector layout. Bytes at positions 2 through 47 of this guest fail the reference layout check. Its SVC instruction yields to Unicorn. Its [virtual mailbox](../custom-firmware/src/board_layout.rs) begins at 0x40000000, where the stock model already observes a timer. Changing the file wrapper cannot replace startup code, clocks, interrupt handling, USB, panel scanning or LCD and LED drivers.

The reference application ends at 0x08036B44 exclusive. The emulator models persistent storage from 0x08037000 and user programs at 0x0803C800 through 0x0803DFFF. The declared limit extends across these regions. Treat the tail as unavailable until the real storage and erase boundaries are established. The update contains no image of the loader below 0x08007800. See the [firmware map](firmware-map.md) for the distinction between measured addresses and synthetic peripherals.

## Next evidence needed

The [board profile and reset experiment](board-profile.md) now cover the first offline checks in steps 1 and 2. The separate startup probe has no drivers and stays outside the package.

1. Identify the actual MCU and board revision independently of the emulator's CPU model. Confirm memory, vector relocation and boot handoff.
2. Keep a separate hardware target and linker script. Validate the complete vector table, reset initialization and storage exclusions offline before adding board drivers. Keep the virtual target for regression tests.
3. Establish the updater's documented acceptance rules and preserve the user's settings and programs. The lab has no evidence of a custom-image installation path.
4. Establish a recovery plan for this specific unit. [Arturia's MCC guide](https://support.arturia.com/hc/en-us/articles/4405748009362-MIDI-Control-Center-MCC-Firmware-Update) documents manual installation of official firmware and entry to bootloader mode with contextual buttons 3 and 4 at power-up. This procedure was not exercised. It cannot guarantee recovery from arbitrary writes or a damaged loader.

No hardware write or mode change is part of this investigation.

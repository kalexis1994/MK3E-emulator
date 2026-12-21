# Community firmware evidence for KeyLab Essential mk3

## MiniLab 3 revision A

[OpenLab](https://github.com/akumanara/openlab-minilab3) reports running its own firmware on a physical MiniLab 3 revision A, including the display, encoder, keys, pads, bidirectional USB MIDI and a return to the stock firmware. The author identifies an STM32G0B1 and uses C, CMSIS and TinyUSB. Revision B has a different USB product ID and lacks the same test coverage. The [protocol notes](https://github.com/akumanara/openlab-minilab3/blob/main/docs/update-protocol.md) separate the container, transfer, and reset. The author explicitly lists the bootloader binary and its exact checks as unknown.

The most useful comparison is the package layout. The local MiniLab 3 1.2.0 and KeyLab Essential 1.2.1 files both use a ZIP manifest with product-specific images. Each application has a 64-byte prefix. MiniLab images start at 0x08008800 and KeyLab images start at 0x08007800. Their destinations differ by 4 KiB. The [KeyLab board profile](board-profile.md) remains a model. Similarities do not confirm identical silicon, bootloaders, memory maps or recovery behavior. No MiniLab code or image was run on the KeyLab.

### Read-only file comparison

The [Rust replay](update-replay.md#openlab-validation-hypothesis) now compares these observations with the archived boot outcomes and tests the effect of removing the application check from the simulated decision.

The [offline audit](../tools/arturia_member_checks.py) tests the two non-cryptographic additive checks documented by OpenLab. The 64 header bytes sum to zero modulo 256. Separately, the application bytes plus the single byte at offset 0x0A sum to zero modulo 256. These arithmetic properties can be tested independently of any USB timings. The [portable report](../tests/fixtures/arturia-member-checks.json) pins the source archives and records the observations.

| Local inputs | Header check | Application check |
| --- | ---: | ---: |
| MiniLab 3 1.2.0, revisions A and B | 2/2 | 2/2 |
| Five official KeyLab releases, models 49, 61 and 88 | 15/15 | 15/15 |
| KeyLab 61 experimental members RF03, RF04, RF05, RF07, RF08 and logo | 6/6 | 0/6 |
| Two unchanged siblings in the logo archive, models 49 and 88 | 2/2 | 2/2 |

The fifteen official KeyLab members contain five distinct application bodies. Repeated transfers of a file add no independent file samples. The logo trial is particularly informative because the original 61 header and executable instructions stayed the same while 99 display bytes changed. The application check distinguishes these two local files even though their header checks and recorded DFU replies agree.

This is a candidate explanation for the observed outcomes. These comparisons cannot establish which component checks the field, when it checks it, whether other conditions apply or whether the CPU entered the application. Previous USB captures excluded the outbound data. The [passive comparison](validation-evidence.md#passive-outbound-comparison) can test the transport assumption on a new capture. Existing failed images remain unsuitable for reuse.

Run `python tools/arturia_member_checks.py` with the local MiniLab installation, five cached releases and six archived trials present. The tool reads files without repackaging, extracting members to disk, opening USB or invoking MCC.

## Other community projects

| Project | Evidence and relevance |
| --- | --- |
| [KeyStep research by Daniel Gruss](https://dsgruss.com/notes/2020/10/02/keystep1.html) | Explores the original KeyStep and its STM32F103. Its update format differs from the KeyLab package. |
| [KeyStep 37 notes](https://github.com/jim-bitbot/keystep37-mod-1-public) | Documents the stock application and evidence behind its maps. The repository does not ship a replacement firmware. |
| [BeatStep analysis](https://github.com/konsumer/beatstep-analysis) | An investigation into a controller using STM32F103. The author presents alternative firmware as a goal. |
| [FreakSwap](https://github.com/doriamxyz/FreakSwap) | Community tooling for changing an engine in a MicroFreak image and using MCC. This concerns a different synthesizer family. |

No source reviewed here confirms an alternate firmware running on the exact KeyLab Essential 61 mk3. The audit relies on local files and the public layout description. No third-party executable was installed.

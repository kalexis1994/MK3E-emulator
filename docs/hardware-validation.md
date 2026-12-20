# Hardware comparisons for build 746

All automated tests run offline. The physical unit reported product 1C75:028C. The local application comes from the 1.2.1 update, build 746. A matching identity reply cannot establish that the hardware runs byte-identical flash contents.

## USB reference

[physical-usb.json](../tests/fixtures/physical-usb.json) contains the connection descriptor from the Windows USB hub, the complete configuration descriptor and the eight MIDI jack names in string-index order (7 through 14). The device serial number was excluded. The physical inquiry on the main MIDI port returned 17 bytes including the SysEx delimiters.

[physical_reference.rs](../tests/physical_reference.rs) compares all 18 device bytes, all 215 configuration bytes, eight names and the identity reply after stripping USB MIDI framing. Only the guest supplies the emulated values. Neither fixture is a boot input.

## Normal and update mode on the same unit

The owner entered update mode with buttons 3 and 4 following the [Arturia procedure](https://support.arturia.com/hc/en-us/articles/4405748009362-MIDI-Control-Center-MCC-Firmware-Update), then powered up normally after the capture. Both normal captures matched all 18 device and 215 configuration bytes in the original reference. The [update fixture](../tests/fixtures/physical-update-usb.json) contains only the device and configuration bytes and the DFU interface label. The serial string was never requested by the capture tool.

| Observation | Normal | Update |
| --- | --- | --- |
| VID and PID | 1C75 / 028C | 1C75 / 028C |
| bcdDevice | 0x1201 | 0x0200 |
| Configuration length | 215 | 27 |
| Interfaces | DFU, Audio Control, MIDI Streaming | DFU only, index 0, label MCU Flash |
| Endpoints beyond EP0 | OUT 0x02, IN 0x81 | None |
| EP0 maximum packet | 64 | 64 |
| DFU class, subclass, protocol | FE / 01 / 02 | FE / 01 / 02 |
| DFU attributes, detach timeout | 0x0B, 255 ms | 0x0B, 255 ms |
| wTransferSize | 64 bytes | 64 bytes |
| bcdDFU | 0x0110 | 0x011A |

Windows reported the same Arturia MIDI driver in both modes. The [offline decoder](../src/firmware/package_audit/usb_modes.rs) checks revision, interface layout and endpoints together. VID/PID and the presence of DFU alone are ambiguous. The raw bcdDevice values are USB revision fields. The capture cannot establish a bootloader software version. The label supplies no memory map. The [private-test reader](usb-identity.md) is separate from the three physical captures. Only simulated descriptors have been tested for that profile.

The [Windows tool](../tools/usb_descriptors.py) opens only the matching parent hub with zero desired access. It reads the [connection information](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ni-usbioctl-ioctl_usb_get_node_connection_information_ex) and [standard descriptors](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/usbioctl/ni-usbioctl-ioctl_usb_get_descriptor_from_node_connection). It never opens a MIDI port, requests DFU state, sends vendor commands or writes to device storage. Windows performs its usual enumeration independently.

For a coordinated physical session only, run `python tools/usb_descriptors.py normal`, then `update` and `restored` separately after the owner changes modes on the same port. The tool expects this unit's profiles, stores captures under ignored `out/` and removes the local port comparison token after a successful return. For routine offline checks use `package-audit` and `rehearse-install`. They load the curated fixtures and never invoke the Windows tool.

## Official firmware reinstallation

In a later session the owner installed 1.2.1 from MCC and reported a successful automatic restart. The recorder observed the same port return from the 27-byte update configuration to the original 215-byte MIDI configuration. See the [capture results and limits](update-package.md#official-121-reinstallation) for transfer counts and timing.

## Performance capture

The player selected Arturia Program and performed a short sequence. The [reference](../tests/fixtures/arturia-program.json) contains the original 201 channel voice messages and driver timestamps in microseconds. The [replay](../examples/physical-panel.json) supplies switch contacts, travel intervals and analog levels. It uses simulated time. Both runs used the main USB MIDI cable.

| Input | Comparison | Limits |
|---|---|---|
| First white, first black, last white | Note-on and release in order on channel 1 for 36, 37 and 96 | Physical velocities 101, 92, 97. A fixed 100-count simulation gives 88, 74, 88 |
| Upper and lower left pads | Channel 10 notes 40 and 36. Lower left pressure starts 63, 95, 111, 119, 123, 125, 126 and returns to zero | The constant simulated pressure produces extra messages. The physical upper pad had no pressure events |
| Knob 1 | All 46 CC 74 values match for the rising and falling sweeps | Step counts inferred from this recording. Mechanical travel and timing need separate measurements |
| Fader 1 | Channel 1 CC 73 rises monotonically to 127 and falls to zero | The replay uses two ADC targets. The physical sweep had 125 messages |
| Central encoder | One right and two left steps produced CC 114 values 64, 65, 64, 63, 64, 63 in both sessions | The driver delivered each pair with one timestamp. The emulator checks byte order only |

## Custom program comparison

The [earlier Cantabile recording](../tests/fixtures/custom-program.json) contains 272 events. The [custom replay](../examples/custom-panel.json) builds a new virtual program based on Arturia defaults, sets the pads to channel 16 and selects user slot 1. No exported Cantabile preset was available. Only the controls exercised in the recording are compared.

The guest matches the three keys and two pads by channel, note number and edge, the first six pressure values on note 40, all 28 knob CC 74 values and the central encoder's CC 114 values 65 and 63. The fader starts at zero and makes two trips to 127 and back. The comparison checks those five endpoints. Travel, pressure duration and ADC trajectories are synthetic. The same encoder in the factory Arturia program sends an extra 64 before each direction value.

### Optional standalone capture

The separate Rust tool listens only to channel voice messages from the exact main input. It never opens an output in listen mode. Capture files under `out/` are ignored by Git. Filter the desired interval and check the program before using a recording as a reference.

```powershell
cargo run --locked --manifest-path tools/identity-check/Cargo.toml -- --listen 90 > out/observed.jsonl
.\build.ps1 test --locked --test physical_reference
```

## DAW program sweep

The [DAW replay](../examples/daw-control-sweep.json) uses the virtual host and the previously recorded RackForge control map. The older hardware record is in `hardware/controllers/arturia-keylab-essential-mk3/MIDI-MAP.md` in the neighboring RackForge repository. This sweep was run against the emulator. No DAW acquisition was sent to the physical keyboard.

The transport buttons produced CC 20–27. Save through Redo and the four display keys produced CC 40–47. Main encoder rotation, push, Bank and Part used CC 116–119. Nine faders covered CC 105–113. Pad banks used notes 36–43 and 44–51 on channel 11.

The player selected DAW Program on the instrument. Two passive recordings on the main MIDI cable contain [100 knob messages](../tests/fixtures/daw-knobs.json) and [66 more](../tests/fixtures/daw-burst.json). The second also contains three CC 110 messages excluded from the rotary comparison. The [test](../tests/encoder_history.rs) infers one positive step per knob message and rounds the gap up to the nearest scan with a minimum of two scans. The emulator keeps its prior values between sweeps. All 166 MIDI triples match, including the change from 26 to 27 after a 3,157 ms pause on knob 9. This checks value accumulation and acceleration for those inputs. The capture does not independently measure mechanical movement or timing.

The second sweep spanned 2,636 ms from the first CC 96 to the first CC 104. The main port recorded no CC 116. It cannot establish how ten distinct rotary controls behave within two seconds.

In the virtual DAW sweep, two knob 9 actions reach the handler but emit no CC. The nine history slots already contain the central encoder and knobs 1–8. The firmware rejects both phases of each step. After a 1,200 ms wait the oldest slot expires and the next action emits CC 104 values 1 and 3. Changing the order makes knob 1 the rejected control. At exactly 2,000 ms the guest still rejects a phase and one scan later it accepts the next one. A physical comparison of this boundary remains open.

## Virtual settings

The lab provides an anonymous information page and a synthetic capacity of 256 KiB at 1FFF75E0. Stored data starts at 08037000 in the model. Only the emulator's data region survives a power cycle. Neither the on-disk package nor the physical instrument is a save target.

| Address | Observed operation |
|---|---|
| 0800C9A2 / 0800C9B0 | Guest read and save. R1 buffer, R2 length, R3 address |
| 08010DF4 / 08010D8C | Guest page erase and programming in two 32-bit writes |
| 0803E000 / 0803E800 / 0803F000 | Boot reads 64, 84 and 52 bytes respectively |
| 0803E800 | The 84-byte record includes bank and program selection. Changing either causes a deferred save |
| 080177E0 / 08017714 | Program loading and built-in program selection |
| 08017654 | Initializes Arturia and DAW from separate tables at 0803255A and 080328D0 |
| 08022E80 | Resolves the output channel. Observed pad parameter values 4FFF and 57FF lead to channels 10 and 11 |

The [bank replay](../examples/remember-bank.json) starts from erased data. It selects bank B and the DAW program, waits for each save, then constructs a new CPU with the previous data pages. The guest replies to the program inquiry with program 1 and sends note 48 on channel 11 from pad 1. A separate test reboots before the delayed save and sees the original home screen. Erase and write completion are immediate. Flash wear, electrical faults and power loss during a write are outside the model.

## User program records

| Address | Observed operation |
|---|---|
| 080163AC | Resolves storage by record type. Program numbers 2–7 select user slots 1–6 |
| 08032C80 | Six 32-bit addresses from 0803DC00 down to 0803C800 in 1 KiB steps |
| 20009CD4 | Active 1,016-byte program. The name starts at byte 8 and parameters start at byte 28 |
| 0801754A | Prepares a program record before storage |
| 200092E4 | Storage context passed to the save routine |

The [Studio replay](../examples/user-program.json) starts with the built-in Arturia preset in temporary RAM. The lab overlays selected parameter values and invokes guest preparation and storage routines directly, then checks all 1,016 saved bytes. This is a local fixture mechanism. The USB template upload protocol still needs mapping. Program selection and inquiry go through the guest USB parser. The original LCD displays Studio after the virtual power cycle.

The template uses 493 indexed parameters. The observed 16-bit fields for encoder CC (13), knob CCs (59–67), fader CCs (249–257) and pad notes (429–444) use the integer part of value × 32,767 / 127. Pad channel fields (301–316) use a divisor of 16. Other fields keep the built-in values. The [storage tests](../tests/user_programs.rs) exercise all six slots, both halves of each page and invalid inputs. The lab never sends user programs to the attached keyboard.

## Captured arpeggio

The physical panel showed Up mode, 1/4 division and 5% gate. The [six captured events](../tests/fixtures/arturia-arp.json) give note numbers 65, 60 and 65, with 2,000 ms between attacks, 100 ms per note and release velocity 64. A quarter note lasting two seconds implies 30 BPM. The rate is inferred from the capture.

The [physical arpeggio replay](../examples/physical-arp.json) edits the original menu using button and encoder gestures. The guest starts at 1/4T, gate 50% and 120 BPM. The replay selects 1/4, 5% and 30 BPM. It presses F slightly before C to model the order of the recorded attacks. The comparison aligns the first note and checks every subsequent edge, note number and release velocity. Playback matches all relative times at 10 ms resolution. Fixed travel produces attack velocity 88, while the captured attacks were 85, 75 and 85. These settings were derived from the same performance used for the comparison.

## Musical timing

The clock model reads the timer settings chosen by the guest. TIM15 at 40014000 supplies updates, TIM2 at 40000000 counts them. With the assumed 64 MHz timer source, the observed prescaler of 7 and reload of 8332 produce about 960 increments per second. The emulator delivers trigger and comparison callbacks in the order observed at 0800841C. The fourth compare at 0801735C reaches 0801BEFC. The application chooses the next deadlines, pitches and gate lengths.

[arp-clock.json](../examples/arp-clock.json) holds two notes and changes from the internal clock to 72 USB MIDI timing pulses at 90 BPM. Successive attacks move from roughly 330 ms apart to 440–460 ms. The replay quantizes pulse delivery to 10 ms scans. Stop alone allowed another attack while both keys remained held. Releasing the keys ended the phrase. External clock and transport behavior still need physical comparison.

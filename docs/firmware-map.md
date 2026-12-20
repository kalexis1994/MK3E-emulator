# Firmware map for Essential 61 mk3 build 746

Windows reported KL Essential 61 mk3 with USB VID 1C75 and PID 028C. This identifies the model. A universal MIDI identity inquiry returned the same 17 bytes on the physical keyboard and in the emulator. See [peripheral evidence](peripheral-evidence.md) for the reply and its limits. The package contains three products. The selected member is `Kle3_fw_2__fw1_2_1_746__2025_08_27.bin`.

After a 64-byte header, 193,348 application bytes occupy 0x08007800 through 0x08036B43. The declared slot limit is 0x0803FFF7. Bytes beyond the application and the bootloader are absent. The archive remains on disk at its installed location. The emulator checks the reference payload digest before applying build-specific addresses. The physical bootloader's acceptance rules remain unknown.

## Observed paths

All ranges below exclude the upper bound. The labels are local analysis names.

| Address | Observation |
|---|---|
| 08008DC0 | Reset handler selected by vector 08008DC1, initial stack 20024000 |
| 080085AC | Sets VTOR at E000ED08 to 08007800 |
| 20000004–2000166C | Initial data copied from 080354DC |
| 20001670–2000D208 | Reset clears the BSS. The harness fills it with A5 first |
| 08035458–080354BC | Constructor array with 25 entries |
| 080081D4 → 08008238 → 0801540C | Application entry, main loop and scheduler |
| 08015284 | Timed task polling. The board increments 2000D1F4 once per pass |
| 08009728 | Constructs display adapter 20002128 and panel driver 20002130 |
| 080096C8 | Runs panel setup and presents the initial image from 20000734 |
| 080172C4 | Selects the UI buffer at 200084F4 + 0x20 |
| 20008514–20008914 | Framebuffer. Byte offset = 128 × floor(y / 8) + x. Bit = y mod 8 |
| 20008914 | Bitmap object. Offset +4 holds the framebuffer pointer |
| 2000891C | Drawing context. Bitmap at +4, cursor at +0x10 and font at +0x18 |
| 0802C594 | Write pixel. R0 bitmap, R1 packed x and y, R2 state |
| 0802BEE4 | Select font. R0 display context, R1 0 for 11 px or 1 for 15 px |
| 0802DE18 → 0802D0F2 | Text and glyph. R0 drawing context, R1 byte count and R2 string address for text |
| 0802C2A4 → 08009718 → 080095B8 | Present eight pages. Each uses B0+page, 10 04 and 128 data bytes |
| 08009516 / 080094CC | Select command or data with GPIO |
| 08012C08 | SPI capture boundary. R1 points to bytes, R2 gives the length |

## Interactive panel

The keyboard tab runs the original reset, main and scheduler paths on one CPU. The logo appears during setup. The version screen and Arturia Program screen appear at roughly 1.7 and 3.4 simulated seconds respectively. Captures from [Arp](../examples/arp-navigation.json) exercise parameter focus, edit, confirmation, page selection and return. [Scale](../examples/scale-navigation.json) changes the root and scale type, reverses the encoder and returns. Holding Chord opens the preset screen.

| Address | Observation |
|---|---|
| 20001C98 | 29 initialized switch descriptors, 40 bytes each |
| 08009340 → 08009034 | Scan switches and report state changes |
| 080099B0 → 08009828 | Scan encoder rows and sample quadrature |
| 0802C484 | Dispatch an event. R1 points at a kind byte, control ID byte and signed 16-bit value |
| 080271AC / 080256C0 | Kinds 1 and 2 reach press and release handlers respectively. R1 holds the ID |
| 08024754 | Kind 5 reaches the turn handler. R1 holds the ID and R2 carries the signed delta |
| 08028014 | Control name lookup used to identify labels |

The descriptor at offset +4 points to a listener containing the ID at +4. Offsets +8 and +12 point to column and row pin descriptors with a port base and mask. The lab reads all 29 mappings from guest RAM and checks for duplicates. Pull-ups keep idle switches released. PB11–PB15 select rows, with active-low contacts on PA9, PA10, PA15, PB8, PB9 and PD9. The firmware handles debounce and hold duration.

PC11–PC15 select encoder rows. The main encoder uses PC11 and the PC9/PC10 input pair. The emulated phase ring, expressed as GPIO masks, is 000, 400, 600, 200 in hex. It starts at 600. A positive virtual step moves backward two positions through the ring. This produces two +1 handler calls and one focus step in the Arp editor. Mechanical detent spacing still needs a physical comparison.

| Hex ID in ascending order | Assigned controls |
|---|---|
| 24–29 | MIDI Channel, Bank, Transpose down/up, Octave down/up |
| 2A–2F | Program, Part, Arp, Chord, Scale, Hold |
| 30–35 | Save, Quantize, Undo, Redo, Loop, Rewind |
| 36–3B | Forward, Metronome, Stop, Play, Record, Tap |
| 3C–3F | Context buttons 1–4 |
| 40 / 41 | Main encoder push / rotation |

All 29 switch IDs produced press and release handler calls in the emulator. Display changes depend on the current program and connected software. The replay event log records the actual handler arguments even when a command has no visible effect.

## Instrument and host

The [peripheral map](peripheral-evidence.md) records the model pins, 61-key contact matrix, all ten encoder descriptors, 36 lamp routes, ADC banks, serial output and virtual USB callbacks. These paths run in the interactive instrument and in scripted replays. The shorter board simulation focuses on startup.

## Model limits

The CPU uses Unicorn's Cortex-M0 Thumb model. The observed stack and peripheral layout are consistent with a Cortex-M0+ family such as [STM32G0B1](https://www.st.com/en/microcontrollers-microprocessors/stm32g0b1kb.html). Identifying the exact silicon still requires independent evidence. An earlier N32G455 label remains unverified.

The board approximates clock, UART, timer and ADC status. Writes to GPIO pins are mirrored to their input register. Other mapped registers retain values. Delay and SPI calls return simulated success. The scheduler uses synthetic ticks. The instrument schedules selected interrupt and DMA completions at scan boundaries. Key travel, analog sampling and virtual USB callbacks use synthetic timing.

The interactive session advances the tick counter by 10 ms per scheduler pass. The short board trace advances by one tick. The keyboard model fills the missing flash tail through 0803FFFF with FF, including settings near 0803E000. The factory information page at 1FFF7000 has a synthetic capacity of 256 KiB at 1FFF75E0. Its other bytes default to zero. The register page at 40015000 retains ordinary memory values. No physical settings or identity were imported. The [hardware comparisons and virtual settings](hardware-validation.md) describe the current storage and timer model. Saved pages survive a virtual power cycle within a session. Only a subset of USB host requests and MIDI traffic has been exercised.

The isolated harness stops before main and calls display routines with its own arguments. It uses 20010000 as temporary string storage only in that harness. The board path runs main instead. The bare processor command stops at 0800FE0A when it reads 40022000 without a peripheral model.

## Next observations

The candidate display event paths at 0802C31C, 08024158 and 080201F0 still require dynamic confirmation. Compare task activity, presentation timing and physical panel orientation before treating the model as a hardware reference.

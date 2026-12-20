# Essential 61 mk3 peripheral evidence

This record applies to the verified 1.2.1 build 746 payload. Addresses are hexadecimal. Local analysis names describe observed behavior. Replays run entirely in the lab.

## Model selection and key contacts

The update member is shared across hardware variants. Loading the correct archive member alone did not select the 61-key scanner. The old all-low pin model selected a 49-key scanner. The emulator now supplies one pin pattern leading to the 61-key branch. The actual electrical straps have not been measured.

| Address | Observation |
|---|---|
| 0800E978 | The model read sequence samples PC5, PC3, PC2. Low, low, high selects variant 1 at 2000168D |
| 08009FC8 | Configures the scanner. Variant 0 selects 49 keys, 1 selects 61, 2 selects 88 |
| 20002368 | Scanner object. At +18 the bytes 3D 08 08 describe 61 keys, eight contacts per group and eight groups. At +20 the row count is 16 |
| 0800A560 | Latches one row from port D and advances the output pattern on port C |
| 08009C22 | Decodes the two sets of eight rows for this variant |
| 0800A220 | Processes contact transitions and timing |

For zero-based physical key k, index the row list [4, 2, 0, 12, 10, 8, 6, 14] by floor(k / 8). The second contact occupies the next row. Index the port D pin list [8, 6, 5, 4, 3, 2, 1, 0] by k mod 8. Both contacts are active low. The 16-bit counter at 40001424 advances by 100 ticks per scan even when USB is disconnected. Travel adds the requested interval before the second contact closes. The prescaler 6399 and a modeled 64 MHz source give a 100 microsecond tick. Contact sampling still runs synchronously. Release opens them in reverse order. Each change invokes sixteen guest row samples with CPU context preservation. Idle scanning and mechanical bounce are omitted.

The initial Arturia program produced notes 36 through 96 in order. At 100 timer counts the observed white-key velocity was 88 and black-key velocity was 74. A C4 at 40 counts produced 115 while a C4 at 300 counts produced 36. Only the firmware computes velocity. The pointer height provides a synthetic travel interval. The tests exercise overlapping contacts, transposition-independent default note numbering and all 61 releases.

## Encoders and light routing

The handler at 08018DF4 tracks nine active control IDs at 2000A9D4. The first entry starts at +4, with 20 decimal bytes per entry. Each stores a 16-bit ID and a last detent timestamp at +8. A full table can reuse a slot after more than 2,000 milliseconds of inactivity. The lab observes the zero return at 08018E78 and records the requested ID and nine ages. Each rejected phase has its own entry. The firmware combines phases at 08018EC8 and evaluates acceleration at 08018F30. Consecutive turns in the same direction within 100 milliseconds can increase the CC step.

Ten descriptors at 20002244 use a stride of 28 bytes with the listener at +8 and the three pin pointers at +16, +20 and +24. The first descriptor uses PC11 and PC9/10. The second shares PC11 and uses PC7/8. The pattern repeats through PC15. The main encoder is 41 and the nine auxiliary encoders are 42 through 4A. Each virtual step advances two phases, one per guest scan. The factory Arturia program generated CC 74, 71, 76, 77, 93, 18, 19, 16, 17 in order. Other programs can assign different messages.

| Address | Observation |
|---|---|
| 0801815C | Scales the RGB components for pad IDs 1C through 23 |
| 080180C0 | Updates the requested 36 RGB triples at 200091F4 |
| 08017FA8 | Compares the requested colors with the dispatched copy at 20009260 and forwards changes |
| 0800E1C4 | Selects a physical light object via 36 eight-byte records at 080309C0 |
| 0800E052 | Stores RGB at object offsets +18 through +1A |

The emulator follows the object pointers and logical IDs in the firmware table. The first 28 lights correspond to switch IDs 24 through 3F in order. The encoder push switch has no lamp in this table. The last eight entries are pads. The UI compresses brightness for legibility. Replay stores unscaled object values. Electrical PWM output, spectral behavior and actual LED luminance remain unmeasured.

## Analog sampling and serial output

DMA writes eleven 16-bit samples per bank at 20007D24. Two banks alternate. The lab delivers the ADC completion interrupt at 080083C0 and calls the firmware timer callbacks at 0800EB84 and 0800EB18. The firmware drives bank selection at 20001A94 + 19. The pad filter starts at 0800D718 and the remaining analog sample dispatch starts at 0800DA88. The simulation supplies twenty banks per 10 ms scheduler pass for sixteen passes after power-on or a change. Held pads continue to sample. The modeled 500 µs period rounds the nominal 500.5 µs period at 64 MHz. Routine 0800D63C groups thirteen pad samples. This gives about 13 ms between pressure updates. The 16-bit microsecond counter at 40014824 runs even while sampling is idle. On overflow the callback at 0800EB84 with handle 20001960 extends the count. The guest reads it through 0800EB04.

| Bank | ADC slot | Control and observed response |
|---|---|---|
| 0 | 0, 1, 2, 3, 7, 6, 5, 4 | Pads 1–8. Default MIDI notes 40–43 and 36–39 on channel 10, with polyphonic pressure |
| 0 | 8 | Pedal CC 64. The simulated initial polarity produced a transition pair at the first full-scale sample. Physical polarity needs calibration |
| 0 | 10 | Modulation CC 1 |
| 1 | 8 through 0 | Faders 1–9. CC 73, 75, 79, 72, 80, 81, 82, 83, 85 in the default program |
| 1 | 9 | Pitch bend. Returning to 2048 produced E0 00 40 |

At 0800ED58 the firmware queues serial bytes. Routine 0800EC9C starts DMA from RAM to 40013828. The lab captures the declared transfer and signals completion on the scheduler boundary. It calls 0800BE9C, which reaches 0800EDB8 to advance the queue. A keyboard sweep exercises more bytes than fit in one 255-byte queue. UART bit timing and external serial input remain outside this model.

## Virtual USB and independent check

The lab models a host at the guest USB controller callback boundary. It handles reset, device, configuration and string descriptor requests, Set Address, Set Configuration and MIDI traffic using guest buffers. The virtual host has no physical I/O. The default session starts disconnected.

| Address | Observation |
|---|---|
| 2000CEF0 | USB controller object, setup bytes at +2C0 |
| 0800FB60 / 0800FAB4 | Reset and control setup callbacks |
| 0800FAC8 / 0800FB3C | OUT receive and IN completion callbacks |
| 0800BF74 / 08011D1C | Timer-driven transmit polling and USB transfer submission |

The returned device descriptor identifies VID 1C75 and PID 028C. MIDI OUT 02 and IN 81 have 64-byte buffers. The lab supports inquiry, DAW session, DAW program selection, individual lights and selected display commands on virtual cable zero. The emulator also accepts a cable selector for each message. A two-line body with two 18-character fields crosses the packet boundary. Tests check the echoed program, LCD update, LED object values, transport, soft buttons, encoder, note and release packets. The guest handles SysEx. USB electrical signaling, packet retries, complete bus enumeration and arbitrary host commands remain unverified.

The 215-byte configuration descriptor contains four cable associations per MIDI endpoint. Read the jack IDs from the class-specific endpoint lists and resolve each embedded jack's string index through a descriptor request. The same names appear in both directions. The [comparison script](../examples/usb-ports.json) probes these paths in the default program after boot.

| Cable | Name suffix | OUT / IN jack IDs (hex) | Observed response |
|---|---|---|---|
| 0 | MIDI | 01 / 03 | The universal inquiry produced a reply here |
| 1 | DINTHRU | 05 / 07 | Note on and off appeared at serial TX. No serial bytes were observed for channel 2 CC 1 value 90 |
| 2 | MCU/HUI | 09 / 0B | No USB or serial reply to the inquiry, note pair or CC in this scenario |
| 3 | ALV | 0D / 0F | Selecting the DAW program here produced an echo on cable 0 |

These observations apply to the script order and scan windows. A missing reply can still accompany internal state changes. MCU/HUI operation in its intended mode needs a separate session.

The separate Rust probe in tools/identity-check sent only the universal identity inquiry F0 7E 7F 06 01 F7 to the physical KL Essential 61 mk3 MIDI port. The device response exactly matched the emulated response after removing USB MIDI packet headers and padding.

```text
F0 7E 7F 06 02 00 20 6B 02 00 05 74 6F 01 02 01 F7
```

This checks the reported identity. It cannot establish firmware byte identity, the physical velocity curve, analog calibration or protocol parity beyond that exchange.

## Execution survey

The thirteen replays in the README survey command reached 7,691 distinct translated block entry addresses, including 89 of 91 registered locations. Compare callbacks two and three remain unobserved. This is a regression baseline for this Unicorn setup. Block boundaries can change with hooks and emulator versions. A named entry can be an observation point or an intercepted peripheral operation. Data and code share the image. A block count cannot establish how much of the application is understood.

Each session starts at reset with erased virtual settings. The first appearance of each block is attributed to an action or to boot. Background tasks and timers also execute during an action. To associate behavior with an address, compare short matched replays and confirm with instruction and register observations.

See [hardware comparisons](hardware-validation.md) for the physical reference and the virtual power cycle. Priority gaps include remaining program parameters, the template transfer protocol, interrupt fidelity, mode-specific cable routing, external sync on hardware, additional display commands, and hardware comparisons across programs. No flash erase or write is performed on the attached keyboard.

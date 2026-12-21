# RF 04 display diagnostic

The question is whether a short, independent application can leave visible evidence of execution without the usual SPI initialization, the USB stack, flash geometry reads or the pad DMA path. The experiment keeps the inherited CPU clock. It shares the application reset assembly with 0.0.3. It has no MIDI, USB, flash writer or application recovery service. Its only output is a fixed, split light and dark **RF 04** marker. It requires the original loader to remain available for official restoration.

## Offline check

Run `./build.ps1 run --locked -- gpio-display` with the verified reference package available. See `out/gpio-display.json` and `out/gpio-display.png`. This command runs offline.

[The guest](../gpio-display-probe/src/display.rs) enables GPIOB and drives only PB3 through PB7. It issues the existing display setup sequence, clears the screen and draws the marker. [The emulator](../src/emulation/native_lcd/gpio_display_probe/mod.rs) maps the core, GPIO and clock registers with an allowlist. SPI, USB, timers and DMA are absent. [The receiver](../src/emulation/native_lcd/gpio_display_probe/pins.rs) samples the data pin on rising edges, checks chip select and reconstructs bytes. The native panel decoder then checks reset, commands, page addresses and the initial clear. The image comes from emulated pin writes.

Eight cases combining two RAM fills, two stack selections and two interrupt masks yielded the same 16,856 rising edges, 58 transfers and 1,024-byte marker. A missing GPIO clock stopped the guest without a transfer. The emulator starts at application reset. It does not test the loader, the electrical pin assignment, real timing, LCD contrast, backlighting or a watchdog.

## Private artifacts

- The flat 2,884-byte guest ends at 0x08008344 exclusive. SHA-256 is `722f415d653525ca9cefa01bcdd24da4d1cd244875cffc616f8451b1d16f346b`.
- The local archive `out/gpio-display-004/RackForge-61-LCD-0.0.4.kle3` is 3,509 bytes. SHA-256 is `fa0ffd06af5cae525e2ecdf83110906f016f3fa6a4cbba9dbae6813542a76b63`.
- The staging check verifies agreement between the local ELF, flat application, emulator report and archive. The official recovery archive is checked independently. The loader's interpretation of the experimental image and its erase extent remain unknown.

## Physical result

**Failed to demonstrate entry. Do not reinstall this image.** The owner reported an MCC error, no visible RF 04 and a keyboard that remained in update mode. The official 1.2.1 restoration then succeeded. Windows reported MIDI, DINTHRU, MCU/HUI and ALV as OK. Both capture sessions and the hub monitor stopped cleanly.

| Observation | RF 04 | Official recovery |
| --- | ---: | ---: |
| GETSTATE | 2 | 2 |
| GETSTATUS replies, all with status 0 | 95 | 6,047 |
| Ordered pairs of states 4 and 5 | 47 | 3,023 |
| First and longest GETSTATUS | 68,982 µs | 2,113,979 µs |
| Median GETSTATUS | 2,979 µs | 2,979 µs |
| Final reply | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| Verified configuration afterwards | MCU Flash, 27 bytes | Normal MIDI, 215 bytes |

The diagnostic's 47 pairs are consistent with the number of 64-byte blocks needed for its 2,884-byte application plus the 64-byte member header. The same size calculation gives 3,023 blocks for the stock member. This is a comparison of counts. The monitor excluded outbound content and cannot confirm which bytes were stored.

The hub verified the return to MCU Flash at 97.000 seconds and normal mode at 198.843 seconds from its own start. Its largest sampling gap was 94 ms. The host logs have separate time origins. Operator sequencing associates the first transfer with the second verified MCU Flash appearance and the recovery with the final normal appearance.

[Portable evidence](../tests/fixtures/gpio-display-trial.json) records the two response traces as summaries and preserves hashes for offline replay. [The reader](../tools/gpio_display_evidence.py) uses the archived application, package and local logs. Run `python tools/gpio_display_evidence.py` to regenerate and `python -m unittest tools.test_gpio_display_evidence` to compare.

The observed terminal reply does not distinguish the two boot outcomes. A sustained display with the diagnostic and no USB would have been consistent with reaching its idle loop. This attempt supplied no such evidence. A loader decision, reset during execution, an incorrect board assumption or a display failure remain possible. Prefer a supported boot-reason report or independent reset trace before further device writes.

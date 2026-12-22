# SMALL refresh 0.0.15

Private KeyLab Essential 61 mk3 lab candidate. The physical unit still runs
[0.0.14](small-controls.md). No hardware FPS or velocity result exists for
0.0.15 yet. Keep the previous bridge with the previous package for comparison.

## Contract

The refresh profile announces 30 Hz and a trailing patch capability via
the private USB MIDI link. Desktop already schedules at the negotiated rate
and skips missed ticks. The bridge forwards the negotiated rate over TCP.
The original 0.0.14 retains its 15 Hz negotiation, four-page splitting
and 3 µs live adjustment. This build leaves the scanner at its normal
12 µs, including the live link. The SysTick period and pin sequence remain
unchanged. Unchanged rows still get sampled. Release debounce, pad
processing and analog readings continue even if digital positions match.

The first image after HELLO is always complete. The adapter retains the
last acknowledged image and chooses a patch only if it reduces the RF packet
size. Type 28 retains the sequence, page mask and key colors of PRESENT.
[The decoder](../native-firmware/src/refresh_protocol.rs) handles unchanged
columns, literals, repeated bytes and uniform bit inversions for moving
selections. A page expands to exactly 128 bytes. Truncated or oversized
runs, missing pages and trailing data are rejected before rendering.
Sequence and color checks run in the original terminal. A failed frame
requires a fresh handshake. The physical ACK follows the final SPI write.

The display sends a single bounded column span per changed page. It services
the 16-entry capture FIFO between pages, including raw fallback frames.
Only the new profile optimizes for speed instead of binary size. There is
still one frame in flight and synchronous SPI. This design requires no new
driver, clock configuration or DMA channel.

## Offline evidence

The ARM test boots twice with different initial memory and processor states.
It injects 24 SysTick interrupts across a single redraw. A simulated middle C
retains its 10-tick travel, velocity 88 and release. The final fader sample
is 1023 and the encoder advances 24 transitions. The test also checks a
four-column write ending at column 127, inversion over the committed page
and rejection of a run crossing a page boundary. The emulator schedules
interrupts synthetically and cannot establish real-time performance.

The bridge tests round-trip every page mask and replay 150 updates per scene.
Both profiles use the same changed-page mask as Desktop. The older profile
splits groups of more than four pages. Counts are the minimum number of
64-byte USB OUT packets needed at 16 MIDI events per packet, excluding
control traffic. Actual USB scheduling and display timing remain unmeasured.

| Synthetic workload | 0.0.14 median | 0.0.15 median | 0.0.15 maximum |
| --- | ---: | ---: | ---: |
| Moving menu selection | 10 | 1 | 1 |
| Meters and counter | 17 | 3 | 4 |
| Every column changes, raw fallback | 26 | 26 | 26 |

## Reproduction

Run from the lab root in PowerShell.

```powershell
$env:RF_SMALL_MIDI = 'refresh'
$env:RF_EXPORT_SMALL_MIDI = '0'
./build.ps1 test --locked --offline --features private-usb-test --lib verify_small_midi_display '--' --ignored
./build.ps1 test --locked --offline --manifest-path tools/small-midi/Cargo.toml '--' --nocapture
./build.ps1 build --locked --offline --release --manifest-path tools/small-midi/Cargo.toml
```

Setting RF_EXPORT_SMALL_MIDI to 1 in the ARM test creates a new private
package after both boots succeed. Existing archives are never replaced.
The original profile fingerprints still guard historical exports.

* Archive `out/small-refresh-015/RackForge-61-REFRESH-0.0.15.kle3`
* Archive SHA-256 `938af8dcd20ec6a4d84738c0569696ec67570b7a06cc329203a564bca3407299`
* USB image with header, 59,920 bytes, SHA-256 `1231cc3bedaacb8156f2a8751721cc693997ad089077618042e0d168dbf089d2`
* ARM payload, 59,856 bytes, SHA-256 `71ab22c15a728843dfbc8c3872ab14328079e69ac512f8cddcaae825ef9b9d03`

## Pending physical measurement

After a separately authorized installation and verification of the USB
profile, close MCC and Desktop and run the matching bridge with
`refresh-check`. The command uses the active session only. It presents
150 frames each of a menu, meters and a changing raw image. The control
requests include buttons, note events, analog values and rotary counters.
The scanner stays at 12 µs. The check releases the session with HELLO.

A passing workload must meet the 33.33 ms schedule, average at least
29.9 confirmed frames/s, keep ACK gaps at or below 50 ms, report
990–1010 scans/s against the PC clock and have zero losses, invalid
encoder transitions, ADC faults or row timeouts. The console reports
each scene separately and returns failure if any scene misses the target.
These are engineering thresholds. This check excludes Desktop rendering
and optical latency. Follow with a real navigation and velocity comparison
before claiming a stable user experience.

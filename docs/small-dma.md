# SMALL display DMA 0.0.17

This is an experimental build for the dedicated KeyLab Essential 61 mk3.
The [physical trial](../tests/fixtures/small-dma.json) measured 30.00 ACK/s
for uncompressed frames, up from 21.79 in the [0.0.16 trial](small-stream.md).
The owner saw the waiting screen. The two USB monitors and the MCC log
captured the install. The submitted bytes matched all 63,768 expected bytes,
including the header. This comparison does not read flash back.

## Results on the KeyLab Essential 61 mk3

The row delay stayed at 12 µs. All scenes charged the switch, event, analog
and rotary requests to the frame budget. The scan continued during SPI.
No test changed the SPI clock or skipped a control poll.

| Scene | Frames | ACK/s | Cycle p95 | Worst cycle | Late frames | Scans/s | Lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Menu | 150 | 29.99 | 15.511 ms | 15.907 ms | 0 | 1002.1 | 0 |
| Meters | 150 | 30.00 | 17.171 ms | 17.351 ms | 0 | 1002.1 | 0 |
| Raw | 150 | 30.00 | 30.725 ms | 31.109 ms | 0 | 1002.1 | 0 |
| Raw while playing | 900 | 30.00 | 30.947 ms | 33.102 ms | 1 | 1002.1 | 0 |
| Raw automatic, paced | 900 | 29.95 | 31.410 ms | 53.832 ms | 3 | 1002.2 | 0 |
| Raw automatic, instrumented | 900 | 30.00 | 31.707 ms | 32.358 ms | 0 | 1002.4 | 0 |

The original playing run received three C4 attacks at velocities 13, 82
and 127, C4/E4/G4, all six releases, 10 left turns, 6 right turns and
fader 1 spanning ADC 0–4095. DMA covered all 7,200 spans (921,600 bytes)
without a fallback or error. Despite the 30.00 mean, one scheduled finish
was late. The longest cycle was shorter than a period, so at least part
of the overrun preceded the timed work.

The diagnostic now sleeps until the last 750 µs of each period and then
spins until the scheduled start. It charges the entire start delay to the
original deadline. This affects only the diagnostic. The new
`refresh-full-check` runs 900 full redraws automatically with the same
control polls, without requiring a dial turn or recording gestures.
The first automatic follow-up had a maximum start delay of 165 µs, yet
the longest cycle took 53.832 ms. Wake-up delays alone cannot explain
these misses. A second automatic run records the slowest scheduled frame
with its start delay, time to ACK and remaining control polls.

In that final run frame 24 took 24.181 ms to ACK and 8.176 ms to poll
controls. The combined duration rounded to 32.358 ms. All 900 frames met
the deadline. This run cannot establish the cause of prior stalls.
Across the three long runs all 21,600 DMA spans completed with no
reported fallback, error or invalid encoder transition. To widen the
margin, evaluate grouping control reads without dropping buffered events.
Measure Desktop separately before extrapolating the bridge rate to the UI.

Comparing the 150 raw frames with 0.0.16, mean time to ACK fell from
39.655 to 23.549 ms. LCD service including scans fell from 19.013 to
7.113 device ticks. USB receive time was similar at 6.193 and 6.240 ticks.

## Pixel path

[The decoder](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/packed_frame.rs) checks seven-bit
cleanliness and the transport sum while unpacking each group. Only scratch
memory changes until the message passes validation. The normal terminal
still checks sequence, geometry and colors. Short requests use the original
decoder. The host tests compare both implementations at every supported
length, with short destinations, damaged checksums, truncated frames,
noncanonical tails and single-byte MSB changes.

[The LCD driver](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/panel/pixel_dma.rs) retains the
existing SPI clock, mode, panel addressing and startup. Commands and spans
shorter than 32 bytes still use polling. For longer spans the driver copies
at most 128 bytes into static SRAM. It pairs DMA1 channels 1 (fixed RX sink)
and 2 (incrementing TX source), using [ST's SPI1 request IDs 16 and 17](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_ll_dmamux.h).
The [STM32G0B1 register definitions](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g0b1xx.h)
and [ST's full-duplex sequence](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Src/stm32g0xx_hal_spi.c)
inform this board model. RX starts first. The foreground waits for both
completions and SPI idle with interrupts enabled. The transfer uses bounded
waits and no DMA interrupt. A failed page cannot produce a success ACK.
After a fault, the next session uses polling until reset. Fault injection
was tested in emulation only.

The LED engine retains DMA1 channel 4. The display clears flags for channels
1 and 2 only. No change to the 1 kHz scan, 12 µs row settling time, ADC,
contact handling, page service points or USB MIDI packing.

## Offline comparison

The [cost test](../src/emulation/native_lcd/small_midi/redraw_cost.rs) counts
guest Thumb instructions from a raw 1,024-byte frame through ACK with the
same USB scheduling in both profiles. The two boot patterns gave equal counts.

| Guest | Through first command | Remaining LCD | After last span | Total |
| --- | ---: | ---: | ---: | ---: |
| 0.0.16 | 71,428 | 23,390 | 2,104 | 96,922 |
| 0.0.17 | 48,829 | 5,413 | 2,103 | 56,345 |

This is 41.9% fewer emulated instructions. The model uses synthetic status
reads and omits physical DMA latency and bus contention. Do not convert
these counts to FPS. Separate tests force 24 scan preemptions per redraw,
including one inside each of eight active DMA waits. They check the image,
ACK, key velocity and release. The two boots also inject a stuck channel
and a transfer error respectively, then confirm successful polling fallback.

## Build and verify

Run `./verify-small.ps1` from the lab root. This runs the default emulator
tests before selecting the dedicated DMA image for the hardware simulation.
Use `-Profile stream` for the previous release. The script restores the
environment and disables firmware export. Default runs leave no screenshots.
Use `-SavePreviews` to write the waiting screen and optionally render a
1,024-byte `out/small-midi-check/preview.bin` supplied by the developer.

For a separate explicit export, the dedicated test accepts
`RF_EXPORT_SMALL_MIDI=1` only after both boots have passed. The exporter
refuses to overwrite an existing file.

* Archive `out/small-dma-017/RackForge-61-DMA-0.0.17.kle3`, 64,292 bytes, SHA-256 `6799e746afb4d7a2b7dcf957eb6137988dd07c9e0ca6312d6b8d30777a019dc2`
* USB image with header, 63,768 bytes, SHA-256 `8800777df8712ecb7472081d3321aa3d2e2f43bb17960810069b866c9054587f`
* ARM payload, 63,704 bytes, SHA-256 `1d051f3846701b60c89db868161ca8af86388ebc6557f60bb0cfac41a405488b`

## Hardware check

Launch `../rackforge/dist/windows-x86_64/rackforge.exe` from the lab root. Desktop connects automatically. Close Desktop before using standalone diagnostics. HELLO adds one capability
byte. The new bridge also recognizes 0.0.16. The existing timing report stays
unchanged. Linked request 31 (empty) returns type 32 with five cumulative
little-endian u32 values in order. They count decode ticks for display
messages, completed DMA spans, their bytes, polling fallbacks for eligible
spans, and DMA errors. Decode ticks are included in preparation time.

Use `refresh-check` for the same three 150-frame scenes, followed by
`refresh-full-play` for 900 raw frames with controls. Retain the
[previous timing and scan criteria](small-refresh.md). Require zero errors
and fallbacks and exactly eight DMA spans and 1,024 bytes per raw frame.
Read the command exit status as well as the frame timing line. Check the
actual LCD and LEDs separately. These workloads exclude Desktop rendering
and do not measure optical latency.

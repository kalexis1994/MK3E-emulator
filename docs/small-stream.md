# SMALL stream 0.0.16

The firmware is an experimental build for the dedicated KeyLab Essential 61 mk3.
The [hardware trial](../tests/fixtures/small-stream.json) confirmed the new
firmware on the keyboard. The 30 FPS target on raw frames remains open.

## Hardware results

USBPcap matched all 61,104 bytes of the selected image over 955 blocks.
The final DFU status was 000100000700. MCC reported completion. The port
monitor observed reconnection with no ETW losses. Windows returned the
101-byte SMALL configuration and both MIDI ports. The owner confirmed
AWAITING CONNECTION and the bridge received the new timing reports.
The comparison covers USB traffic only. No flash readback was performed.
The capture processes stopped and the original MCC log configuration hash matched.

| Scene | Frames | ACK/s | Cycle p95 | Missed deadlines | Scans/s | Lost |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Menu | 150 | 29.98 | 19.709 ms | 0 | 1002.4 | 0 |
| Meters | 150 | 30.00 | 18.908 ms | 0 | 1002.4 | 0 |
| Full | 150 | 21.79 | 46.633 ms | 150 | 1002.4 | 0 |
| Full while playing | 900 | 21.78 | 46.571 ms | 900 | 1002.3 | 0 |

Both commands returned a failed timing verdict. Raw throughput improved
by 38% from the [0.0.15 baseline](small-refresh.md) of 15.78 ACK/s.
All 1,050 raw cycles exceeded the 33.33 ms target. The automatic full
cycle averaged 39.655 ms through ACK and 6.231 ms polling controls.
Inside the ACK interval, reception averaged 6.193 ticks, remaining preparation
13.440 ticks and LCD work with scanning 19.013 ticks. Even eliminating
the control round trips alone would leave the average over budget.
Measure packet decoding, framebuffer copies and SPI waits separately in
the next experiment. Preserve the 12 µs row delay and keep the raw workload.

During 900 raw updates the three middle C strikes had velocities 13, 34
and 115. The C major chord included notes 60, 67 and 64 before the first
chord release. All six releases arrived. Fader 1 reached both ADC endpoints
and the encoder registered 12 left and 8 right after the start gesture.
The two runs reported zero invalid encoder transitions. These are bridge
measurements with synthetic scenes. Desktop rendering and optical latency
were outside the measurement.

## What changed

A raw frame contains 1,024 LCD bytes. With the RF envelope, seven-bit packing
and USB MIDI events it takes 26 OUT transfers. The previous build waited for
foreground processing after every transfer. The new [EP1 queue](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/bulk/burst.rs)
holds up to 25 complete continuation packets in RAM. Only full cable-zero
CIN 4 packets qualify. A short packet, ending, unexpected event or a full queue
retains the original backpressure. Reset discards pending work. Processing a
buffered packet cannot rearm over a newer pending packet.

The foreground drains bounded groups, checks the SysEx and RF framing, and
only acknowledges a successful presentation after the last SPI busy wait.
Pixel transfers use a fast readiness check with a bounded fallback. The
clock, key scan period, 12 µs row delay, ADC configuration, and page-by-page
scan processing are unchanged. There is no speculative commit or dropped-frame
success path. The bridge still sends ordinary raw pixels when a patch would
be larger.

## Instrumentation

The 0.0.16 HELLO reply extends the 0.0.15 capability body by one byte (1).
Use the new bridge. Older bridges compare the complete reply. The new bridge
also understands 0.0.15. Request 29 has no body and requires a linked session.
Response 30 contains four little-endian u32 cumulative counters. Subtract
snapshots modulo 2^32 around the complete workload.

| Counter | Measurement |
| --- | --- |
| Frames | Successful nonempty LCD refresh calls |
| USB OUT | First through last OUT interrupt of the frame |
| After OUT | Last OUT to start of page writes, including remaining decoding |
| LCD with scans | Page writes including interleaved scanner work |

The device uses the nominal millisecond SysTick. The timestamps include
interrupt scheduling delays. USB OUT can overlap decoding of earlier packets.
The host separately measures image generation through ACK and the subsequent
switch, note, analog and rotary round trips. Device timings are inside the
host's image-to-ACK interval. Do not add the two sets. Neither measures
optical latency. No extra requests are sent during the timed loop.

## Verification

The same two ARM boots exercise both RAM patterns. The stream test resets
mid-burst and then sends a complete raw frame with no foreground service
between transfers. It checks backpressure, exact pixels, ACK sequence, note
velocity and release across 24 synthetic scan preemptions, and counter deltas.
Further frames drain at irregular boundaries and wrap the ring. A damaged
frame returns the error reply and the waiting image. The injected schedule
does not model the actual USB host or the CPU cycle cost.

Run from the repository root in PowerShell. Export is opt-in and refuses
to overwrite a previous archive.

```powershell
$env:RF_SMALL_MIDI = 'stream'
$env:RF_EXPORT_SMALL_MIDI = '0'
./build.ps1 test --locked --offline --features private-usb-test --lib verify_small_midi_display '--' --ignored
./build.ps1 test --locked --offline --manifest-path tools/small-midi/Cargo.toml
```

* Archive `out/small-stream-016/RackForge-61-STREAM-0.0.16.kle3`, 61,637 bytes, SHA-256 `6cb86e6a6eda73acec7a7d795884aaef33b143becd75e3d5c9bde4b8bf298784`
* USB image including header, 61,104 bytes, SHA-256 `3c797c8f7fa74387d3a8df2c98ae94e2788a5df3053aca0c1c5d2c53e9e5d8a8`
* ARM payload, 61,040 bytes, SHA-256 `fabefe339cbd034a2b660e4178b95ada035a4f19a200c836cedbaf342f777b87`

## Repeating the trial

With the installed 0.0.16 and Desktop, MCC and the live
bridge closed, use the matching executable in `out/desktop-small-016`.
Run `rackforge-small-midi.exe refresh-check` first. This repeats the menu,
meter and uncompressed workloads with 150 frames per scene. Compare each
against the [previous measurements and criteria](small-refresh.md). A single
missed deadline, lost scan, invalid rotary transition or invalid timing
sample fails the check. Save the stage means even on failure.

The separate `refresh-full-play` trial starts on a deliberate encoder turn
and exercises 900 raw frames with note, fader and encoder logging.
`refresh-play` retains the meter workload. The raw pattern changes rapidly.
The operator can look away and use the console report. These benchmarks
exercise the bridge and physical device independently from the Desktop UI.

## Desktop feedback

`out/desktop-small-016/Start SMALL.cmd` also works with 0.0.15. In Components
the first row disables Up, the last disables Down and interior rows restore
both. The encoder respects these same endpoints. Circular lists retain both
directions when there are multiple choices. Disabled actions retain their
glyphs with a gray legend and dotted tab outline. On monochrome panels the
outline is the visual cue. An inactive physical soft key stays off even with
a remapped palette or a surface animation.

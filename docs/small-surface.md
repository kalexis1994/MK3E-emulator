# KeyLab Essential 61 mk3 surface firmware 0.0.11

This private Rust build adds 29 switch contacts and 36 logical RGB outputs to [the interactive SMALL panel](small-panel.md). The 28 lit buttons include four display keys. The encoder has a switch and no lamp. The eight pads have lamps but their pressure sensors need a separate analog driver. The keyboard matrix, additional encoders, wheels, pedal and faders are outside this build.

## Using the host

Keep one MIDI client open. Use the matching bridge from tools/small-midi. It accepts the display-only, four-key and complete surface profiles. Desktop still receives its existing SMALL handshake and gestures. A stock 0.0.10 bridge does not understand the longer USB capability reply.

* Run `rackforge-small-midi.exe surface-check` with the bridge closed to test hardware. Each logical light is requested for about 650 ms in order, alternating red, green and blue. The host checks all six pages of effective values after every change. The last frame turns all lights off. The monitor prints device ticks, raw, debounced and long-held masks and switch events for up to 120 seconds including the walk. Set RF_PANEL_STOP_FILE to a fresh path and create that file to stop early. This diagnostic keeps the waiting screen on the LCD.
* Run `rackforge-small-midi.exe switch-check` for a five-minute switch session without the light walk. It has the same release behavior and stop file as `surface-check`. Both diagnostics negotiate a fresh session and require the 0.0.11 capabilities.
* Run `Start SMALL.cmd` to start the matching host pair. In Settings → Screen select Components and enable SMALL output. Save changes to [surface.txt](../tools/small-midi/surface.txt) beside the bridge while connected. Profile changes are checked every 300 ms. Invalid edits leave the previous valid profile active. A blank file clears assignments. [panel.txt](../tools/small-midi/panel.txt) still controls global brightness, hold time, dial calibration and logical soft key mapping.
* Light effects run on the PC at the Desktop polling cadence using device time. Buttons and the LCD continue sharing one physical USB MIDI pair. Lost switch events end the session to avoid dispatching a partial chord. The next link starts fresh. The two-second timeout, USB reset and protocol errors release the lights and return the terminal to idle. No configuration is written to device flash.

## Mapping

Light names in logical order match the button indices for the first 28 positions.

| Zero-based slots | Names |
| --- | --- |
| 0–5 | midi_channel, bank, transpose_down, transpose_up, octave_down, octave_up |
| 6–11 | program, part, arp, chord, scale, hold |
| 12–15 | save, quantize, undo, redo |
| 16–19 | loop, rewind, forward, metronome |
| 20–23 | stop, play, record, tap |
| 24–27 | soft1, soft2, soft3, soft4 |
| 28–35 | pad1, pad2, pad3, pad4, pad5, pad6, pad7, pad8 |

Switch index 28 is encoder push. It has no relation to lamp 28. Additional bindings can target switches 0–23. The five native SMALL controls retain their dedicated event path and are also visible to diagnostics. The first matching contact in a chord must already be down when its trigger is pressed. A chord consumes the modifier tap. Holding a trigger suppresses its tap even when the hold has no assignment.

```text
light play = pressed 003311 00FF55
light soft1 = steady 00AAFF
light tap = blink 4488FF 900
light pad1 = pulse 9900BB 1800
light pad2 = fade 0066FF CC00FF 2400
tap rewind = previous
tap forward = next
hold stop = back
tap bank+play = push
```

Colors use RRGGBB. Periods are 300–60000 ms. Pressed takes idle and down colors. Unspecified soft keys inherit SMALL colors, and other unspecified lamps are dark. Valid actions are confirm, previous, next, back, hold_confirm, hold_previous, hold_next, hold_back, push, left and right. These are SMALL actions. The example does not start a DAW transport.

## USB contract

The [MIDI envelope](small-midi.md) carries one RF v1 request at a time. Lengths and integers are little endian. Hello returns the six existing capability bytes followed by 11, 29, 36 and 1 for firmware patch, switch count, lamp count and diagnostic revision. Only the negotiated session accepts the following commands.

| Request | Reply payload |
| --- | --- |
| 8, empty | 9, tick, raw, stable and held masks (four u32), dropped count (u16), then 0–12 events |
| 10, 36 RGB triples | 11, accepted lighting revision (u32) |
| 12, page 0–5 | 13, page (u8), brightness (u8), lighting revision (u32), six effective RGB triples |

The 64-event FIFO preserves edge order. The low six bits are switch index plus one. Flags 0, 0x40 and 0x80 indicate press, hold and release. Each snapshot drains up to twelve events and clears its dropped counter. A snapshot does not consume SMALL gestures. Tick is measured at sample time. The raw value is the latest sampled contact level, not an analog measurement. The stable mask uses three consecutive samples. The hold threshold follows the volatile settings request.

A triple is either three values from 0 to 63 or FF FF FF for automatic behavior. Each write replaces the whole override layer. The output applies the brightness setting then caps aggregate channel units at 756, equivalent to four white soft keys at maximum. This is a conservative software limit. Actual supply current and emitted colors require hardware observation. Reading back software state cannot prove that a lamp illuminated. Only fixed-purpose reports and RAM settings are exposed.

## Offline verification

Use `$env:RF_SMALL_MIDI='surface'` and `./build.ps1 test --locked --features private-usb-test --lib verify_small_midi_display '--' --ignored` in a separate PowerShell process. Preserve the original 0.0.9 through 0.0.11 archives. Historical rebuilds are restricted to replay. The [0.0.12 performance profile](small-performance.md) adds the keyboard and pad diagnostics.

The standard verify_panel_routes test compares all positions with descriptors initialized by the original 1.2.1 application. The two ARM replays exercise GPIO, USB IRQs, debounce, simultaneous presses, hold timing, FIFO loss, the LCD, PWM data reconstructed from DMA, lamp readback, malformed frames and disconnect behavior. Host tests cover profile validation, chords, effects and packet rejection.

## Physical check on the KeyLab Essential 61 mk3

The [sanitized record](../tests/fixtures/small-surface.json) combines the paired port and USB monitors, the closed MCC log and the subsequent MIDI diagnostics. The host sent the exact 25,216 bytes of the selected package (64-byte header and 25,152-byte application). There was no flash readback. The device returned as RackForge SMALL MIDI, displayed the waiting screen and answered the 0.0.11 capability request.

* The host checked six pages after each of 36 single-lamp frames and the final dark frame. The owner saw every lamp light up one at a time in multiple colors. The observation does not identify every position or validate every RGB channel individually.
* The four soft keys and encoder click arrived first. The second session captured the six left buttons, twelve transport buttons and six right buttons in physical row order. All 29 presses had matching releases. On the right, the physical rows are Program/Part, Hold/Chord and Scale/Arp. The USB slots remain in the logical order above.
* Play produced a tap. The follow-up session ended without events, so a long Play press remains unverified. Repeat with `switch-check` and look for `Switch play press`, `Switch play hold` and `Switch play release` in order.

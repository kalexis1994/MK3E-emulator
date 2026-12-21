# KeyLab Essential 61 mk3 auxiliary controls 0.0.14

The 0.0.14 lab build extends [0.0.13](small-velocity.md) with nine faders, nine rotary encoders, pitch, modulation and pedal readings. The physical keyboard runs 0.0.14. Both diagnostics have ended. The USB identity is private and shared.

## First physical trial

The [sanitized record](../tests/fixtures/small-controls.json) combines the paired USB trace, MCC progress and bridge diagnostics. MCC confirmed completion. All 35,176 submitted bytes matched the local member over 550 blocks. The owner reported a working device and Windows confirmed RackForge SMALL MIDI. The control pages answered on the real unit. The transfer comparison does not read back flash.

* Each fader moved in order. The lowest readings were 2–5. Logged maxima ranged from 3,158 to 4,091, so these gestures do not establish a common upper endpoint. A new session read back the same final positions within 24 counts.
* Pitch started at 1,967, spanned 947–3,059 and returned to a logged 1,962. The next session opened at 1,963. Modulation spanned 989–3,051. These are sampled ranges, subject to the console change threshold.
* All nine knobs produced substantial counts. The pass reported as leftward produced positive counts. The two passes did not establish a reliable sign convention for both directions. Knobs 5 and 9 flagged diagonal transitions. Keep these flags separate from the net movement counters.
* The switch pedal showed two low–high–low cycles. Low values near 45 and high values near 4,090 are consistent with the reported switch. A temporary `switch 45 4090` profile previewed CC64 values 0 and 127. The bridge was restored to raw mode.

The first diagnostic ended after roughly 243 seconds with a channel timeout. The affected request and the cause are unknown. The bridge verified the same USB profile and re-armed without a reflash. Device ticks advanced from 253,999 to 290,792. No summary from the interrupted session was assumed. The interrupted session retains initial values and changes of at least 24 counts.

The second diagnostic ended cleanly after 266,135 scans at a 12 µs row delay. The pedal channel reported 39 distinct logged values including a sustained rise and return. The ADC extrema were 43 and 3,401. The player did not establish a physical midpoint or confirm both mechanical stops. A temporary continuous preview used 51 and 3,389 after the movement, so only its idle value was checked live. These observations establish a variable signal. They do not establish a final calibration. The console file is back in raw mode.

Knob 5 produced 115 pairs of −1 then +1, alternating between phases 2 and 0 in the second session. Each pair canceled, with zero final displacement. No other knob moved in that session and no diagonal was flagged. The cause of these oscillations remains open. Before driving software parameters, check the signed direction in an isolated test and reject incomplete detents. Preserve raw transitions for diagnostics. The timeout also needs request-specific logging to distinguish host and device causes.

## Acquisition

The [stock ADC and encoder observations](peripheral-evidence.md) supply the following provisional routes. Physical endpoint values, knob direction and transitions per detent still need confirmation.

| Input | Source | Report |
| --- | --- | --- |
| Faders 1–9 | Bank 1, channels 8 through 0 | Nine unsigned 12-bit values in panel order |
| Pitch | Bank 1, channel 9 | Raw position including the spring return |
| Modulation | Bank 0, channel 10 | Raw position |
| Pedal | Bank 0, channel 8 | Raw value independent of pedal polarity |
| Knobs 1–9 | PC11–15, PC9/10 then PC7/8, skipping the central encoder | Signed cumulative quadrature transitions and current phases |

Request 14 arms the performance scanner. It holds PB10 high through the key sweep, reads the first 11 ADC channels, returns PB10 low and scans the rotary matrix before sampling the other bank. Pad processing continues with channels 0–7 of bank 0. The firmware discards a failed analog pair and reports the existing ADC fault. Keyboard and digital knob acquisition remain independent of valid analog readings. The [control scanner](../native-firmware/src/performance/controls.rs) stores positions and phases in the same timestamped queue as the keyboard. Desktop navigation still uses the separate central encoder.

## USB contract

The [RF v1 protocol](../native-firmware/src/control_protocol.rs) adds two empty requests to the armed session. Both replies have 36 bytes including the six-byte RF header. All integers are little endian. Byte ranges below are inclusive and start at the first RF byte.

| Request and reply | Bytes 6–9 | Bytes 10–33 | Byte 34 | Byte 35 |
| --- | --- | --- | --- | --- |
| 24 → 25 | Capture tick in ms | Twelve u16 values in table order | ADC fault | First sample available |
| 26 → 27 | Capture tick in ms | Nine wrapping i16 counters, u16 diagonal mask, u32 packed two-bit phases | Reserved zero | First sample available |

Only consume available pages. Ignore analog values on a fault. Successive requests can straddle a scan. A diagonal phase change latches the corresponding knob bit until re-arm and contributes no motion. Use wrapping differences between polls. Opposite movements between consecutive polls can cancel. These are transition counters, independent of MIDI CC assignments and mechanical detent count.

## One diagnostic session

After a separately coordinated installation, run the matching bridge with Desktop closed.

```powershell
./out/desktop-small-014/rackforge-small-midi.exe performance-check
```

The bridge reads the two pages during performance snapshots and retains the existing key and pad monitors. It logs raw movement in steps of at least 24 ADC counts and includes every polled reading in the final extrema. Move the faders individually, turn the knobs both ways, move both wheels and let pitch return to rest. Compare pedal readings at rest, halfway and fully pressed. Record each pedal separately. The current firmware and bridge diagnostic do not route these messages into the audio engine.

The bridge checks [pedal.txt](../tools/small-midi/pedal.txt) beside the executable every 250 ms. Use one active line. The endpoints below are examples. Measure the actual released and fully pressed readings in raw mode.

| Setting | Behavior |
| --- | --- |
| `raw` | Default. Preserve the reading without guessing polarity |
| `continuous 3980 105` | Preview CC64 from 0 to 127 over the measured span, clamping outside it |
| `switch 0 4095` | Preview 127 at normalized values ≥72, 0 at ≤55 and retain the last state in between |

Both calibrated profiles accept either endpoint order. Invalid edits preserve the previous profile. Calibration runs on the PC and writes nothing to flash. Changing profiles cannot add intermediate values if the pedal input only delivers two levels.

## Offline verification

```powershell
./build.ps1 test --locked --manifest-path tools/small-midi/Cargo.toml
$env:RF_SMALL_MIDI = 'controls'
$env:RF_EXPORT_SMALL_MIDI = '0'
./build.ps1 test --locked --features private-usb-test --lib verify_small_midi_display '--' --ignored
```

The [ARM tests](../src/emulation/native_lcd/small_midi/performance/controls.rs) inject channel values and quadrature phases. They exercise both wheel paths, pedal endpoints and intermediate levels, panel order, both knob directions, diagonal rejection, ADC failure and re-arm. The existing keybed, pad, display and panel checks also run. Emulated conversion latency and electrical settling remain synthetic.

The private archive `out/small-controls-014/RackForge-61-CONTROLS-0.0.14.kle3` contains a 35,112-byte application plus a 64-byte header. Offline transfer comparison covered all 35,176 bytes. Archive SHA-256 is `0cdbdcd95f96ce234acb173251aa5fbd848716af1e4f2d136f82d5aaed4d0093`.

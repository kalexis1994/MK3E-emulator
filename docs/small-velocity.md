# KeyLab Essential 61 mk3 row timing firmware 0.0.13

This experimental profile extends [0.0.12](small-performance.md). The physical KeyLab is running 0.0.13. Subsequent timing experiments use the normal RackForge SMALL MIDI connection. Keep the firmware and shared lab USB identity private.

## Physical results

The [sanitized session record](../tests/fixtures/small-velocity.json) includes MCC progress, USB transfer comparison, port timing and the five-minute diagnostic. MCC completed the update. USBPcap matched all 33,640 submitted bytes across 526 blocks. The owner saw the waiting screen. Windows verified RackForge SMALL MIDI and the device answered the 0.0.13 timing requests. The USB comparison does not read back flash.

At the default 12 µs, 37 attacks on nine keys produced 19 velocities from 13 through 127. Travel ranged from 1 to 215 ms. Every attack had a release. The first three low C attacks took 40, 25 and 3 ms and yielded velocities 32, 45 and 121. Several keys sounded simultaneously. Key 37 appeared in the cumulative first-only mask without a Note On. No individual snapshot captured that contact. A partial press and a spurious reading remain possible. The second-only mask stayed clear.

The live settings changed without restarting the diagnostic. Peak row sweeps measured 316.44 µs at 12 µs, 246.44 µs at 8 µs, 442.44 µs at 20 µs and 316.44 µs after restoring 12 µs. The alternative waits were tested at rest. No faults or lost events were reported. The full sweep was recorded separately below. The improved travel measurements are consistent with row settling, but the new capture queue also changed the implementation.

The ARM replay checks all eleven reported intervals for low and middle C against the recorded velocities. It verifies the mapping from measured contact intervals to note events. It cannot measure physical finger force or establish the electrical settling threshold.

## Full keyboard and pad sweep

The [second session](../tests/fixtures/small-velocity-sweep.json) at 12 µs delivered all keys 1–61 in order with one matching release each. The 61 intervals ranged from 3 to 16 ms, producing 14 velocities from 65 to 112. Every key appeared in the first-only mask and the second-only mask stayed clear. All eight pads registered in order with matching releases, velocities from 73 to 112 and no reported ADC fault.

Key 37 (MIDI 72) produced one attack at 8 ms and velocity 94, followed by one release. The snapshots show first contact alone, both closed and first alone on release. A separate idle check recorded no contacts over 61,848 sweeps. The neighboring-key stimulus was skipped, so the cause of the earlier first-only observation remains unknown. Both diagnostics released the scanner.

## What changes

A residual low column from the previous row could explain why all 71 recorded key attacks had zero travel. The [row reader](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/performance/settling.rs) now waits after every selector write, including transitions between first and second contacts. The minimum wait defaults to **12 µs**, adjustable from **1 to 20 µs** in one-microsecond steps. These are trial settings. The velocity curves and the 1 ms sampling interval are unchanged.

The reader uses the 16 MHz SysTick downcounter and handles one wrap. It limits each wait to 64 polls. A timeout discards the incomplete sweep and increments a session fault counter. SysTick captures raw rows and pad samples into a [16-frame queue](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/performance/capture.rs). Foreground processing uses the original sample tick for each event. Skipped frames increment the existing loss counter, as do dropped note events.

## Live experiment after installation

With Desktop closed, run the matching diagnostic from the repository root.

```powershell
./out/desktop-small-013/rackforge-small-midi.exe performance-check
```

* The diagnostic arms the scanner for up to five minutes. It provides RF telemetry only. The standard Desktop launch script does not arm the keyboard scanner or route notes into a DAW.
* Edit `out/desktop-small-013/keybed.txt` beside the running executable. Save one entry such as `settle_us = 12`. The bridge checks the file every 250 ms. Missing or invalid settings leave the last requested value in place. The 0.0.12 profile skips timing commands.
* Check `active_us` and `requested_us`. A change is pending until both contacts of every key are open, releases have cleared and no old samples are queued. Re-arming restores the firmware default. The host reapplies the file when the next diagnostic starts. No flash settings are written.
* Start with slow, medium and fast strikes on low C and middle C. Look for a first-only contact before the second closes, increasing `travel_ms` on slower attacks, distinct velocities, matching releases and no extra bits. Repeat on black keys, a chord and the full keyboard. Verify pads separately.
* Compare a shorter and longer delay under the same playing conditions. Release every key between changes. Record both contact masks, the reported delay and the peak sweep duration. If both contacts always close together even at 20 µs, investigate row selection, polarity and contact order before changing the curves. A timer fault or loss count makes the run unsuitable for calibration.

## RF v1 extension

The [shared protocol](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/settling_protocol.rs) uses the existing SysEx envelope. The hello payload ends in the decimal bytes `13 29 36 1 61 8 1 1` after the first six panel fields. Arm with request 14 as in 0.0.12. Request 22 has an empty payload for a read, or a single byte for a new minimum delay. Reply 23 returns 26 payload bytes, little endian.

| Payload offset | Type | Meaning |
| --- | --- | --- |
| 0, 1 | u8 each | Active and requested delay in µs |
| 2 | u16 | Saturating timer timeout count since arm |
| 4 | u16 | Peak row sweep in SysTick cycles, modulo 16,000. Divide by 16 for µs |
| 6 | u32 | Completed sweeps at this setting |
| 10, 18 | u64 each | Keys ever seen with only the first or only the second contact closed |

Bit 0 is note 36. The masks accumulate observations across attacks and releases, so a first-only bit by itself cannot establish contact order. The peak covers the row sweep only. It cannot prove the entire interrupt fits within 1 ms. Applying a new delay clears the peak, sweep count and masks. Session teardown clears the timing state.

## Offline evidence

The [ARM replay](../src/emulation/native_lcd/small_midi/performance/timing.rs) models a **synthetic 6 µs** residual and advances the simulated counter by 16 cycles per read. With a 1 µs wait, middle C triggers velocity 127 prematurely and shows a ghost bit. With the default wait, low C and middle C each produce velocities 13, 88 and 127 for travel of 100, 10 and 1 ms. The test also covers 61 simultaneous keys at 20 µs, changes during a held note, release debounce, timing rollover, a stalled counter, delayed foreground service, overflow, invalid requests and re-arming. The electrical settling threshold and real scan budget still require measurement.

```powershell
./build.ps1 test --locked --manifest-path tools/small-midi/Cargo.toml
$env:RF_SMALL_MIDI = 'velocity'
$env:RF_EXPORT_SMALL_MIDI = '0'
./build.ps1 test --locked --features private-usb-test --lib verify_small_midi_display '--' --ignored
```

Export mode 1 creates a new archive only after both guest boots pass. The private file is `out/small-velocity-013/RackForge-61-VELOCITY-0.0.13.kle3`. SHA-256 is `e817f7af164d8202d62ab89124c8dd1860f3095b41822f070bdeff12a52c4902`. The 33,576-byte application and 64-byte header matched all 33,640 bytes in an offline transfer simulation.

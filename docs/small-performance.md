# KeyLab Essential 61 mk3 performance firmware 0.0.12

This private ARM profile extends [0.0.11](small-surface.md). The display, switch and light protocols continue to use the existing RackForge SMALL MIDI pair. A host explicitly arms a separate performance scanner and polls it over RF SysEx. It returns MIDI note messages inside the RF envelope and one pressure value per pad. The standard Desktop bridge still handles display, buttons and lights. Standalone MIDI streaming to a DAW and routing into Desktop's audio engine remain separate work.

## Physical results on firmware 0.0.12

The [sanitized record](../tests/fixtures/small-performance.json) pairs the closed MCC session with the two USB monitors and the performance diagnostic. All 31,632 bytes sent to the device matched the selected member. The monitor did not read back flash. The owner saw the waiting screen, the device reappeared as RackForge SMALL MIDI and the new capability exchange and scanner commands succeeded.

* The sweep delivered notes 36–96 in order with matching releases. The chord registered 60, 64 and 67 simultaneously. All 71 recorded key attacks had zero measured travel and velocity 127, including the repeated middle C. The simulated velocity curves therefore cannot compensate for the physical scanning error.
* During the sweep, 58 keys showed an additional first-contact bit on the same column of the next row in scan order. The three exceptions correspond to unused positions beyond key 61. These were contact bits, not additional note events.
* For slow middle C, the first and second masks already contained key 25 when the first active snapshot arrived. Key 57 appeared only in the first mask 745 ms later. Slow low C showed an analogous extra bit for key 49 after 1,180 ms, but no Note On. These differences are between host snapshots, not precise travel measurements.
* All eight pads arrived in order, followed by another pad 1 strike. The nine attacks had matching releases, with velocities from 44 to 105. Varying pressure on pad 1 produced 20 distinct nonzero readings from 62 to 121. No ADC fault was reported. The largest raw reading observed before the pad test was 9. This session did not calibrate each pad against a known force.

### Reproducing the velocity failure

The [row settling replay](../src/emulation/native_lcd/small_midi/performance/row_settling.rs) applies each selected row's active-low contacts to the following row as well. With the unchanged 0.0.12 ARM image, that single assumption reproduces maximum velocity, zero travel and the extra bit pattern across all 61 positions. It also matches the sequence of masks for slow middle C. The low C omission requires an additional assumption in this model, a short second-only reading before the first recorded snapshot. The host did not capture such a reading. The replay checks states and order, not elapsed time.

The first follow-up experiment should vary the delay between selecting and reading a row, record the intermediate contact transitions and compare against both the clean and residual models. The current loop waits 16 NOPs before the read. Keep the velocity curves unchanged for that comparison. Require independent A-only intervals, no extra contact bits, variable velocity, paired releases and a responsive USB session.

## Diagnostic session

Use the matching bridge with other clients closed. The normal bridge and the diagnostic are alternative users of one MIDI pair.

```powershell
./out/desktop-small-012/rackforge-small-midi.exe performance-check
./out/desktop-small-012/rackforge-small-midi.exe performance-check 160 64
```

The two forms use the same provisional attack and release thresholds in 12-bit ADC units. Pass a different pair to change the thresholds in RAM. The host requires 0 ≤ release < attack ≤ 4095. Start with all keys and pads released. The command monitors for five minutes or until the file named by RF_PANEL_STOP_FILE exists. It reports contact masks, key travel, attacks, releases, ADC readings, gated pressure, fault status, observed range and coverage. Diagnostic traffic never targets another MIDI output.

1. Check idle levels and ADC fault status before playing. Collect all eight raw ranges while touching each physical pad independently. A sample page is a snapshot. A short strike may only appear in the event peak.
2. Sweep the keys from left to right. Expect notes 36 through 96, one press and one release each. Compare slow and fast attacks on a white and a black key, then hold one note while playing others.
3. Tap and hold each pad, then vary pressure. Compare physical positions to the reported notes and check that releasing the pad clears its pressure. Adjust the thresholds above idle noise and below the smallest intended hit.
4. Repeat after reconnecting with a key held. Release it completely before striking it again. Check the display, surface controls and lights in a separate session.

## Wire format

All integers are little endian. Use the [SMALL MIDI envelope](small-midi.md), one outstanding request at a time. Hello returns the original six panel capability bytes followed by `12 29 36 1 61 8 1` in decimal. Every reply below fits a single 64-byte USB transfer. The payload excludes the six-byte RF header.

| Request | Reply | Payload |
| --- | --- | --- |
| 14, attack and release as u16 | 15 | Applied thresholds, then one ADC fault byte |
| 16, empty | 17 | Tick u32, first contact, second contact and sounding masks as three u64 values, lost count u16 |
| 18, empty | 19 | Tick u32, eight raw u16 values, eight pressure bytes, active mask u8 and ADC fault u8 |
| 20, empty | 21 | Tick u32, lost count u16, then zero to four six-byte events |

Bit zero represents the lowest key or pad 1. Each event contains a three-byte MIDI message, age in milliseconds capped at 255 and a u16 measurement. Key attacks carry travel in milliseconds capped at 65535. Pad attacks carry the raw peak. Releases carry zero. Use the tick of each reply independently. Different pages may straddle a scan. The FIFO preserves 128 note edges. A full queue discards incoming edges and latches a saturating loss count. On loss, release downstream voices and restart the session. Poll again promptly if a batch contains four events.

Hello, a USB reset, malformed RF traffic or two seconds without a complete request clears the scanner. A new arm command replaces the previous performance state. Contact masks remain available on an ADC fault. Code 1 means initialization failed. Code 2 means a scan failed and active pads were released. A new arm retries initialization.

## Evidence and assumptions

* The [build 746 model](peripheral-evidence.md) supplies the contact layout and reference velocity samples. SysTick targets 1 ms. The first contact starts timing, the second triggers a note on channel 1. Both contacts must remain open for two scans to release. The existing white and black curves clamp travel at 100 ms. Simultaneous closures get maximum velocity.
* The stock replay test `verify_pad_adc_routing` observes an ascending ADC selection of channels 0–10, analog PA0–7 and PB10 set on bank 1 and cleared on bank 0. The new driver selects bank 0 and samples only channels 0–7. The ADC setup follows [ST RM0444, chapter 15](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf#page=349). The exact MCU and electrical behavior still need confirmation.
* Pad order uses ADC slots 0, 1, 2, 3, 7, 6, 5, 4. Channel 10 notes are 40–43 then 36–39. A four-sample window ends early on release. Attack velocity uses the upper seven bits of the peak with a minimum of one. Pressure uses the upper seven bits of the current active sample. Two consecutive samples at or below release end the note. These are provisional response choices.
* The ARM replay verifies both warm startup patterns, 61 independent key paths, a full chord, selected travel times, all pad routes, pressure, release bounce, invalid contact order, ADC timeout with a held pad, FIFO loss, reset and existing display and surface behavior. Synthetic readiness and instruction counts cannot establish physical conversion time, contact settling, noise, sensor polarity or velocity calibration.

## Reproduce offline

```powershell
./build.ps1 test --locked --lib
./build.ps1 test --locked --manifest-path tools/small-midi/Cargo.toml
$env:RF_SMALL_MIDI = 'performance'
./build.ps1 test --locked --features private-usb-test --lib verify_small_midi_display '--' --ignored
```

Keep RF_EXPORT_SMALL_MIDI at 0 for this historical replay. The [0.0.13 timing work](small-velocity.md) shifted one panic line number in the rebuilt 0.0.12 application. Use the preserved package for the physical record. The verifier checks the application fingerprint, builds the package and exercises the guest before creating the archive. The private output is `out/small-performance-012/RackForge-61-PERFORMANCE-0.0.12.kle3`. The 31,568-byte application and 64-byte header yield 31,632 transfer bytes. Archive SHA-256 is `4909a1bb85c21001aee70d29170c09a6ba911e276d3e906cc59270877eafb66d`. The matching bundle under `out/desktop-small-012` reuses the 0.1.44 Desktop binary and includes the rebuilt bridge. No device transfer is performed by these commands.

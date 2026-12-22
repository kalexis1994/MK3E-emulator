# MK3E-emulator · Engineering handoff

**Repository split.** Initialize the `firmware/` submodule with
`git submodule update --init --recursive`. Make firmware changes in
[MK3E-firmware](https://github.com/kalexis1994/MK3E-firmware).
Its tagged builds publish the verified packages. This repository owns the
emulator, experiments and offline validation. The historical paths below
describe the original lab. Keep the submodule pinned during comparisons.

**Start here.** [0.0.17 display DMA](docs/small-dma.md) is installed. Launch `../rackforge/dist/windows-x86_64/rackforge.exe` directly. Reuse that path for every local Desktop build and preserve the adjacent profiles. The [hardware trial](tests/fixtures/small-dma.json) averaged 30.00 ACK/s with full frames while playing. All six note attacks and releases, dial and fader arrived at the host. One of 900 cycles missed its deadline. The automatic 900-frame follow-ups missed three and zero respectively. No lost events or DMA faults. The final run passed, but repeatable zero misses under load and the end-to-end Desktop rate remain open. Run `refresh-full-check` with Desktop closed for per-stage timing of the slowest cycle. No reflash needed.

**Workspace layout.** Desktop connects the enabled Arturia .rfcontroller automatically through Controller API 1.5. The driver lives in the sibling rfcontroller-arturia-keylab-essential-mk3 repository. Choose the display view in Controllers → Package. Close Desktop before standalone USB diagnostics. Emulator tests use a separate loopback connection. The verified active image remains under `out/small-dma-017`. Earlier bundle paths in historical notes describe the original trials. Disposable builds and generated screenshots have been removed. The owner’s local `out/lab-recordings.zip` contains the original USB sessions, MCC logs under `local/` and the historical 0.0.9–0.0.14 packages with distinct installed fingerprints. For offline replay, extract into an empty private folder and pass that folder to `replay-update --captures`. Keep this archive private.

**Previous baseline.** [0.0.16 stream](docs/small-stream.md) was tested on the KeyLab and in the emulator. The [hardware trial](tests/fixtures/small-stream.json) measured 29.98 FPS for menus, 30 FPS for meters and 21.79 FPS for raw frames. The 900-frame raw playing test reached 21.78 FPS with no reported scan losses. The matching Desktop and bridge in `out/desktop-small-016` also support 0.0.15 and contextual key lights.

**Earlier baseline.** [0.0.15 refresh](docs/small-refresh.md). The three monitors confirmed the upload and reconnection. The bridge sustained 30 FPS through 900 meter updates with the owner playing. No reported scan losses. Uncompressed full frames ran at 15.78 FPS. See the [hardware record](tests/fixtures/small-refresh.json).

**Previous control measurements.** The [0.0.14 controls](docs/small-controls.md) trial matched all 35,176 submitted bytes. Nine faders, nine knobs, both wheels and the two pedal types responded. The first monitor timed out. Re-arming worked without a restart. The second diagnostic ended cleanly and pedal.txt is back in raw mode. Investigate ±1 oscillation on knob 5, diagonal transitions on 5 and 9, signed direction and the first timeout before mapping to live parameters. The gradual pedal needs endpoint calibration. Use performance-check in out/desktop-small-014. No further installation is needed for those measurements.

**Previous hardware result.** The physical KeyLab ran [0.0.13 adjustable keybed timing](docs/small-velocity.md). The [physical record](tests/fixtures/small-velocity.json) confirms 33,640 matching transfer bytes, 37 attacks on nine keys with 19 velocities, no zero travel and 37 releases. The bridge changed the wait from 12 to 8 to 20 and back to 12 µs in one session. The three monitors and the diagnostic ended. The [follow-up sweep](tests/fixtures/small-velocity-sweep.json) confirmed all 61 notes and eight pads with matching releases. Key 37 worked normally and no contacts appeared in a separate idle check. Neighbor-induced activation remains untested.

**Previous performance trial.** The physical KeyLab ran [0.0.12 performance](docs/small-performance.md). The [hardware check](tests/fixtures/small-performance.json) matched all 31,632 transfer bytes. The owner saw the waiting screen. All 61 notes and all eight pads arrived in order. Pads responded to velocity and pressure variation. Every key attack measured 0 ms and velocity 127. A separate slow low C changed both contact masks without a note. The emulator reproduces the sweep anomaly with one row of residual input. Check row settling before changing velocity curves. See the linked document for the limits of that hypothesis.

For the historical 0.0.12 profile use `performance-check [attack release]` in out/desktop-small-012 with Desktop closed. It explicitly arms the scanner and receives key and pad events over RF SysEx. The private archive is in out/small-performance-012. The three capture sessions and the diagnostic ended. Desktop instrument routing is still pending.

**Previous surface test.** The [0.0.11 hardware check](tests/fixtures/small-surface.json) matched all 25,216 transferred bytes. The owner saw every lamp light up in sequence and the host received all 29 switch presses and releases in the requested order. Individual lamp colors and positions and a physical Play hold still need confirmation. Use `switch-check` to repeat the button test without cycling the lights. The matching bundle under out/desktop-small-011 includes panel.txt and surface.txt. Keep the private package under out/small-surface-011 local.

The [SMALL panel](docs/small-panel.md) profile runs on the physical KeyLab Essential 61 mk3. The 0.0.10 transfer matched all 22,992 bytes. The USB host received the four soft key taps in order and 57 turn events in each direction. The owner confirmed the display changed and the four RGB colors matched. Build the host from tools/small-midi and keep panel.txt beside the executable. The archive and Desktop bundle are private local artifacts under out/small-panel-010 and out/desktop-small-010.

The [real Desktop navigation check](tests/fixtures/small-desktop-navigation.json) used the running Desktop Components gallery. The keyboard acknowledged 133 frames on the second link. The four buttons and both dial directions reached Desktop without simulated events.

The [physical gesture check](tests/fixtures/small-panel-gestures.json) then confirmed encoder push (9) and all four holds (5–8) on 0.0.10. Pressing the dial on Cutoff opened the editor. Holding key 4 returned to Studio. The configured threshold was 650 ms. This test did not measure physical press duration.

The [standalone SMALL MIDI display](docs/small-midi.md), experimental 0.0.9, ran on the physical KeyLab Essential 61 mk3. The PC sent 24 numbered screens, verified 24 acknowledgements and polled the last sequence. Desktop's headless gallery received 34 confirmations and one more on reconnect. The owner confirmed the visual changes and return to waiting. The physical keys, encoder and lights are disabled in that build. Keep the dedicated firmware separate from the default emulation profile.

Earlier the [Rust startup display](docs/rust-splash.md) executed inside build 746. The owner saw `RF RUST TICK 0010` and the program screen returned. The USB capture matched all 193,952 bytes and identified the normal profile.

[Native LCD and SMALL](docs/native-lcd.md) run from a separate ARM reset through modeled GPIO and SPI. The laboratory host uses EP0 for diagnostics, EP1 for SMALL and EP2 for MIDI through modeled exceptions. Use **OpenNativeLab.cmd** to exercise the native guest. Both [display trials](docs/update-package.md#second-display-trial) returned to MCU Flash. The independent [pad trial 0.0.3](docs/entry-signal.md#physical-result) also ended in MCU Flash. The [RF 04 trial](docs/gpio-display-trial.md) also returned to MCU Flash. The [RF 05 USB marker](docs/usb-entry-trial.md) was absent both immediately after the attempted installation and after a button-free power cycle. Official 1.2.1 restored normal operation after all five attempts.

Working branch `codex/keylab-native-lcd` starts at `4beb5ec` in MK3E-emulator. The sibling RackForge checkout is at `62d40c35`. The Cargo package and build cache still use `keylab61-lab`.

## Boot diagnostics on the second PC

**Previous control.** The [corrected RF TEST control](docs/logo-trial.md#physical-result-with-corrected-sums) returned to normal on the KeyLab Essential 61 mk3. The owner saw the changed logo. The passive comparison matched all 193,412 bytes. That trial kept the original application code unchanged and preceded the Rust startup display.

Run `./build.ps1 run --locked -- replay-update --captures out --archives out --output out/openlab-study` to reproduce the [OpenLab hypothesis](docs/update-replay.md#openlab-validation-hypothesis). The application sum alone separates eight evaluable Update outcomes from twelve normal observations. The eight failures used six distinct archives. RF01 and RF02 still lack original bytes. A simulated early return also produces Update. No historical trace confirms that the loader rejected an image.

The [OpenLab comparison](docs/community-firmware.md) covers the earlier trials. A published MiniLab 3 application checksum at 0x0A matches 15 official KeyLab members across five releases. All six earlier experimental 61 members fail that check, including the first logo trial. The corrected logo control is separate from that historical dataset.

The [MCC counter replay](docs/validation-evidence.md#what-the-mcc-byte-counter-measures) aligns 3,365 progress samples with the three complete MCC and USB recordings. All three runs target PID 652 and reach 193,412 bytes. MCC reports "Entering App Mode" while the mode request is pending even when the keyboard returns to Update. The earlier captures cannot verify outbound content or identify the internal validation rule.

The [validation evidence](docs/validation-evidence.md) covers the logo trial and nine same-size normal transfers with identical DFU replies. Five identified mode changes have no additional captured transaction before reconnect. Both archived application variants reach normal MIDI identity when started directly in Unicorn. The observable differences do not establish loader rejection or physical execution.

The [RF05 repeat](docs/usb-entry-trial.md#repeat-with-failed-enumeration-monitoring) returned directly to Update in the observations. Official 1.2.1 restored normal mode. No RF05 marker or matched failed-enumeration identity appeared. Both post-transfer USB sequences matched their manual controls including the qualifier STALL. Entry and rejection remain unresolved. The monitors stopped.

The [Windows history study](docs/usb-boot-history.md) aligned 21 Kernel-PnP removals across nine observation windows. The PC had a revision-specific OS descriptor cache entry for each official profile and none for RF05. The simulated guest preserved its live counter across a USB reset and restarted it on fresh entry. Physical entry is unresolved. The new event 197 failure filter has synthetic coverage only.

The [manual enumeration comparison](docs/boot-enumeration.md) identified a Device Qualifier STALL in both Update and normal boots with MCC closed. Five older post-DFU windows match the failure position and language sequence. Their second request type remains unknown. This failure position cannot distinguish application entry from rejection.

The [entry observations](docs/entry-observations.md) check one completed instruction in five matching historical diagnostics. None exposed a peripheral write. In a separate build 746 run through normal USB enumeration, the guest did not read the candidate reset flags. No hardware reset cause was observed.

The [branch study](docs/boot-paths.md) forks the detached USB peripheral before comparing outcomes. The Update observations still fit both retention in the loader and an interrupted application returning to the loader. The two RF08 instruction budgets stop inside the register loop. Neither the USB profile nor the timing comparison identifies physical entry.

The [offline Update replay](docs/update-replay.md) models the USB port, DFU status sequence and Arturia mode transition separately. The local check compared 61,052 DFU events from 18 logs. Port timings and the reconnect profile remain recorded inputs. The replay never jumps to application code. Keep the Unicorn reset experiment separate until there is evidence of a physical handoff.

The [DFU upload probe](docs/dfu-upload-probe.md) saw a USB STALL and then dfuERROR with errSTALLEDPKT on the first device-selected upload request. Zero bytes were received. No firmware was written. The monitor stopped and the same port matched normal mode after the operator power-cycled the keyboard. The reason for rejection and the protection state are unknown.

The [61-key logo trial](docs/logo-trial.md) changed 99 display data bytes and only the corresponding ZIP CRC fields. The original instruction stream remained identical. The physical attempt ended in Update with an MCC error. The official recovery returned to normal. Both transfers completed the application-mode USB request. The paired observation leaves loader rejection and application entry unresolved. Do not reinstall the experimental archive.

The [display execution marker](docs/display-execution-marker.md) compares stock startup with a temporary host-side intervention in emulated RAM. Only logo transfer 37 changes. A separate ARM guest reproduces the same marker on modeled pins with USB unmapped. These are offline controls. No physical handoff or Update display state was established.

The [offline reset-to-USB replay](docs/boot-timeline.md) counts 321,158 stock instruction entries through D+ and exercises both PLL configurations. A single timeout recovers and a double timeout traps before LCD or USB. The RF 08 prefix can run silently in the emulator. Both physical trials returned too early for a completed countdown under the model. Application entry remains unresolved. No new installation was performed.

The [official 1.2.1 three-monitor run](docs/official-update-timeline.md) matched the predicted application-mode request once, with a successful USB completion after 499.885 ms. MCC exited polling at state 5 and logged completion 1775 ms later. The normal USB profile, logo and program returned. MCC closed, both monitors stopped and the original logging configuration was verified. No custom firmware was involved. The earlier RF 08 request identity and custom execution remain unresolved.

The [MCC log audit](docs/mcc-logging.md) identifies a usb notice that prints the translated polling exit state before MCC selects the download result. A manual startup and shutdown produced a [filtered log](tests/fixtures/mcc-log-startup.json) with two USB initialization warnings and no update markers. The original configuration hash was verified after shutdown. The subsequent live transfer established the polling exit. Cross-clock alignment is approximate.

The [MCC result path](docs/mcc-update-flow.md#how-mcc-chooses-the-download-result) keeps a low progress byte and separately translates the full worker error. A rediscovery counter expiry can yield Timeout even with successful wire status. The actual RF 08 dialog source is unresolved. The [official transfer check](tools/official_mode_transition.py) now has a live positive match and negative historical controls.

The [Windows driver analysis](docs/mcc-driver-dispatch.md) follows the application transition into the signed SYS file. The installation profile and registry agree on DFUProtocol 2. The driver initializes a 5000 ms timeout. The new official trace confirmed the predicted request. The reason for its duration is unknown.

The [DLL transition audit](docs/mcc-app-transition.md) follows the final state 7 path through worker state 4 and the return to application mode. The physical descriptor permits the download helper to return success without polling again. The nominal 1 ms poll interval maps to a 16 ms Sleep argument under a separately sampled Windows clock increment. The later official trace matched the predicted USB setup. The DLL has an explicit Update check on entry and no equivalent direct call after application rediscovery in the observed worker. No device was accessed for this audit.

The [MCC host audit](docs/mcc-update-flow.md) connects four MCC call sites to the installed driver API and checks the host progress translation. The polling loop can exit at Entering App Mode. MCC internal 7 means Failed while wire DFU state 7 means manifestation. Keep these fields separate. The older captures cannot identify the request. This analysis required no hardware or firmware changes.

The [RF 08 repeat](docs/entry-delay-activity.md) returned to Update. The owner restored official 1.2.1 and the USB profile and program returned to normal. Both captures show a control submission about half a second before disconnect. Only the recovery has a matched request and completion. The command is unidentified. The single failed completion after enumeration occurs in both outcomes. Neither signal establishes a rejection or a processor reset. Recheck the current USB mode before any hardware work.

The [reconnect comparison](docs/after-manifestation.md#where-the-synchronized-captures-diverge) covers fifteen reconnects, including five synchronized transfers. The two RF 08 attempts returned about 21 ms sooner than the official runs while detached. The [detailed LCD replay](docs/native-lcd.md#original-build-746-evidence) now executes the original SysTick handler and display delays. Two six-tick waits and 2107 SPI bytes precede the stock USB attachment request. The model does not assign the measured gap to a particular routine. Custom application entry, processor reset and loader rejection remain unresolved.

The [early status experiment and transfer comparison](docs/dfu-read-map.md#early-status-and-transfer-endings) recorded five idle status replies with MCC closed after a manual normal-to-Update boot. The first GETSTATUS completed 595.997 ms after host connection. All nine historical transfers had identical final status bytes and overlapping response times across outcomes. Validation and application entry remain unknown. Both monitors exited and the last verified profile was Update. This experiment did not write firmware.

The [USB label comparison](docs/dfu-read-map.md#configuration-and-interface-strings) verified indices 4 and 5 on the physical device in both modes. The Rust package audit now resolves the MIDI jack strings by endpoint order. After the Update reads, the owner returned to the official program. The final profile was normal. No firmware was written in this experiment.

The [manual Update restart](docs/dfu-idle-reader.md#first-observed-state-after-a-manual-update-restart) test captured a first GETSTATE reply 400.179 ms after USB connection, 83.256 ms after the Update profile. It matched the steady reading. The observed boot was manual with the official firmware installed. The timing does not establish application entry or explain RF 08. The observers exited. The owner left the keyboard in Update.

The [standalone DFU reader](docs/dfu-idle-reader.md) verified GETSTATE and idle GETSTATUS through the installed driver with MCC closed. The [paired API and USBPcap evidence](tests/fixtures/dfu-idle-reads.json) contains four replies and eight frames. No firmware was transferred. The last verified mode for that separate experiment was Update. Check the live profile before further work.

[RF 08](docs/entry-delay-trial.md) returned to Update before the register countdown could finish. Both actual transfers used a common clock per session. No pulse signature appeared. The official package restored normal operation. Neither a loader rejection nor a reset was established. Do not repeat RF 08.

[After manifestation](docs/after-manifestation.md) matches seven historical tails to two passive boots. RF 07 and stock both appear to wait roughly 0.52 s before disconnect. This is an estimate. The paired observer was calibrated without writing firmware. The keyboard returned to normal.

See the [DFU read map](docs/dfu-read-map.md) for two verified read-only rounds without MCC and the first status timing across twelve captures. Application entry remains unknown.

[RF 07](docs/port-pulse-trial.md) was tried once after the calibration. The owner saw an MCC error. USBHUB3 recorded a single 104.494 ms disconnect followed by MCU Flash. The expected five pulses were absent. Recovery with stock 1.2.1 produced a 125.228 ms disconnect and a verified normal profile. All observers stopped. Run `python tools/port_pulse_evidence.py` on the original PC or read the [portable result](tests/fixtures/port-pulse-trial.json). Do not repeat the installation. The decision to enter the application is still unknown.

The preceding [USBHUB3 calibration](docs/usb-port-edges.md) observed three stock reconnects about 100 ms before enumeration started. The owner returned to normal operation. Both monitors stopped cleanly. A synthetic five-pulse marker matched in Unicorn only. Physical detection of short pulses and custom handoff remain unverified. The calibration used stock firmware throughout.

[RF 06](docs/early-entry.md) is an offline first-instruction experiment. Run `./build.ps1 run --locked -- early-entry` to compare RF 03 through RF 06 with all system and peripheral pages absent. The new guest reaches its SRAM checkpoint in 24 instructions. Freshness requires an execution trace. There has been no sixth physical installation.

The [follow-up](docs/boot-diagnostics.md) adds an offline `diagnose-boot` command and a separate read-only Windows hub monitor. The owner confirmed the Arturia logo and program on a normal power cycle. A second coordinated check verified normal → MCU Flash → normal on one physical port. Those baseline cycles involved no installation. UCX initially failed with StartTrace error 5. An owner-approved elevated session later succeeded. See the [capture calibration](docs/boot-diagnostics.md#second-pc-capture-calibration) before resuming. The hub monitor can identify the two modes but cannot read DFU transactions or prove loader handoff.

After the restart USBPcap 1.5.4.0 passed the MIDI identity calibration and captured 6,048 DFU replies during a coordinated official 1.2.1 reinstall. [The offline comparison](docs/boot-diagnostics.md#first-complete-usbpcap-trace-on-the-second-pc) matched the earlier PC's complete status sequence. The KeyLab returned to normal, all four ports were OK and both monitors stopped. The later 0.0.4 trial and recovery have their own captures. Recheck the live bus, address and device mode for every new session.

The [0.0.5 evidence](tests/fixtures/usb-entry-trial.json) includes the extra power cycle. Windows verified normal → MCU Flash → MCU Flash → MCU Flash → normal on one physical port. The diagnostic produced 180 DFU replies and the official recovery produced 6,048. Both ended in the same status. The lab cannot infer whether reset ran. Use `python tools/usb_entry_evidence.py` for local replay and `python -m unittest tools.test_usb_entry_marker` for regression checks. The next discriminating observation would be an independent execution trace or a supported boot decision report.

The [0.0.4 evidence](tests/fixtures/gpio-display-trial.json) pairs two distinct USBPcap traces with one continuous hub log. The owner saw an MCC error and the keyboard remained in update mode without a visible RF 04 marker. The official recovery succeeded. Both captures ended with the same six status bytes. No application entry or flash contents were verified. Reproduce offline with `python tools/gpio_display_evidence.py` and `python -m unittest tools.test_gpio_display_evidence`. The KeyLab is on the official firmware and the monitors are closed.

The [entry signal](docs/entry-signal.md) is a separate offline ARM guest. The owner identified the purple 1/8, cyan 5/4 and green 2/3/6/7 stages on stock DAW Program with host MIDI playback. Run `./build.ps1 run --locked -- entry-signal` to compare all three frames against the stock encoder and exercise two autonomous cycles in Unicorn. The physical loader remains unobserved. No earlier display image contains this signal. During the later 0.0.3 attempt the owner saw no pad activity. The same-port capture verified normal → MCU Flash → MCU Flash → normal after official recovery. See the [portable record](tests/fixtures/entry-signal-trial.json). The monitor did not capture DFU traffic. Keep the private folder out/entry-signal-003 and out/boot-20261221T001830476243Z intact.

The display rebuild is 12,116 bytes. Its digest differs from both preserved trial digests, so do not treat it as a replay of 0.0.2. The owner has no additional recordings. In the display model, an isolated USB clock timeout still leaves RF / FLASH on screen. Both clock timeouts can leave the guest at idle without either observable. The two previous physical failures remain unexplained.

## Resume on a different PC

Use branch `codex/small-keylab-integration` in the sibling RackForge checkout. On a clean Windows checkout run `python -m unittest -q tools.test_keylab_status tools.test_keylab_ucx` first. This ran 14 checks and skipped one private replay. The [curated four-session evidence](tests/fixtures/display-trials.json) travels with the checkout. For Rust, follow the baseline below. The development PC passed the locked suite, the private USB library and board tests and both ignored display checks. Its local LLVM wrapper is machine-specific. The tracked Windows build script uses the MSVC setup described below.

Full Python discovery with `python -m unittest discover -s tools -p 'test_*.py' -q` passed 29 checks on the source PC. It requires additional inputs under `out/stock-history`, `out/ghidra/catalog` and `out/private-usb`. Running it without those files produces missing-file errors. Keep them outside Git.

The [reset comparison](docs/update-package.md#reset-and-usb-attachment-on-the-display-diagnostic) needs the original local inputs. For an exact replay, transfer privately the original 1.2.1 package, both display directories under `out` and the four status folders referenced by `SESSIONS` in [the offline audit](tools/bank_display_trial.py). Preserve the archived binaries before rebuilding. Ghidra 12.2 and the JDK locations are in [Compare-ArmReset.ps1](tools/Compare-ArmReset.ps1). A fresh clone contains neither the private captures nor the local Ghidra installation.

The first unresolved question is whether the loader ever enters the diagnostic reset handler. The USB timing correction passed the emulated redraw tests and still produced the same physical result. The owner could not confirm a transient LCD message. Look for independent evidence of application entry before proposing any further physical trial. Do not retry any of the five failed packages.

## Product direction and working agreements

- Target the black Arturia KeyLab Essential **61 mk3**. Keep the original application available as an independent reference. The longer-term goal is complete instrument control and deep RackForge integration, including plugins, while retaining useful keyboard behavior.
- Keep firmware, emulation and RackForge responsibilities separate. Finish the board and firmware work before expanding `rfcontroller` or `rfplugin`. Avoid unrelated changes in the sibling checkout.
- Use modular Rust with descriptive English identifiers, small files and explicit contracts. Keep screen rendering independent of transport and input processing. Preserve the native egui panel, 61 keys, four unnumbered light strips and lamp-colored labels and symbols.
- Respect the user's request to leave the desktop alone. Use headless commands. Nothing here requires the keyboard. Do not run `tools/identity-check` as part of a test, change device mode, send MIDI, edit presets or flash the instrument. Coordinate any future physical session with the user first. An attached keyboard can control a live DAW.
- Keep vendor files, raw captures, serial numbers, build products and generated reports out of Git. The curated regression fixtures are in [tests/fixtures](tests/fixtures). Save new local output under `out/`. Preserve unrelated working tree changes.

## Four execution paths

| Path | What actually runs | Current limit |
| --- | --- | --- |
| Original, `src/emulation` | Verified Arturia Thumb instructions in Unicorn, from reset through scheduler, UI and selected peripheral callbacks | Synthetic peripheral readiness, scan timing, DMA and interrupts. Delay and SPI routines are normally intercepted. The optional `lcd-trace` path executes the SPI routine. |
| [Custom Rust](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/custom-firmware/src/main.rs), `19e2baf` | Independent `no_std` ARM application, native waiting screen, optional local menu and SMALL terminal | Two initial vector words, SVC yield and a virtual 4 KiB register page at `0x40000000`. On the candidate board this conflicts with TIM2. Keep this path as a working reference. |
| [Startup experiment](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/startup-probe/src/reset.s), `d69d198` | Independent Cortex-M reset code, [linker script](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/startup-probe/memory.ld) and Rust entry | Verification stops before the first Rust instruction. Interrupt handlers park. No peripheral drivers, host link or LCD output. |
| [Native LCD](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/main.rs) | Independent boot, SPI LCD, GPIO keys and dial, simulated USB enumeration, three fixed diagnostic queries and SMALL fragments | The harness supplies IRQ8 and SysTick events, exception stacking and return. ARM foreground code handles bulk packets. SysTick sends MIDI independently of SMALL. The host decodes TIM3 DMA frames for four soft lights and eight pads. The model checks 16 GPIOC selector writes per key scan. Physical USB, LED and key timing remain unverified. |

**Frequent trap.** A successful virtual SMALL session, a matching vector layout and an exact reconstruction of the original ZIP are three different results. None tests bootloader acceptance or proves hardware compatibility.

## Reproduce the baseline

Use PowerShell 7 in this repo, stable Rust MSVC x64, Visual Studio C++ Build Tools, CMake and Python with pip. [rust-toolchain.toml](rust-toolchain.toml) requests `thumbv6m-none-eabi` and `llvm-tools-preview`. [build.ps1](build.ps1) configures Ninja, libclang and the external target directory. [build.rs](build.rs) compiles three standalone images. The reset probe goes through ELF and LLVM objcopy to preserve the flash load address of RAM initializers. Rebuild before using an existing executable.

Default input on the development machine

```text
C:\ProgramData\Arturia\MIDI Control Center\Firmware\keylab-essential-61-mk3_Firmware_Update_1.2.1.kle3
```

Another copy of the same build works with `--firmware PATH` on the CLI. Integration tests use `$env:KEYLAB_FIRMWARE`. Even the custom GUI opens the installed package. Without the package, run the first test command below. Output directories are generated locally and absent on a fresh clone.

```powershell
git status -sb
.\build.ps1 test --locked --lib --test scene_contract --test custom_firmware --test small_terminal
.\build.ps1 build --locked
.\build.ps1 test --locked
.\build.ps1 clippy --locked --all-targets --no-deps '--' -D warnings -A clippy::chunks_exact_to_as_chunks
.\build.ps1 fmt --all '--' --check
rustfmt --edition 2024 --check firmware/custom-firmware/src/main.rs startup-probe/src/main.rs firmware/native-firmware/src/main.rs

$lab = "$env:LOCALAPPDATA\keylab61-lab\target\debug\keylab61-lab.exe"
& $lab package-audit
& $lab board-profile
& $lab native-lcd
& $lab rehearse-install
.\build.ps1 build --locked --example small_roundtrip
pwsh -NoProfile -File "$env:LOCALAPPDATA\RackForge\build-tools\Build-Small.ps1" -Target Roundtrip
& $lab board --ticks 0
& $lab disassemble initialize_panel --count 48
& $lab replay examples\arp-navigation.json --output out\arp
& $lab replay examples\virtual-usb.json --output out\virtual-usb
```

The full lab suite passed 85 tests with the 1.2.1 package. The cross-project test passed separately. Rustfmt passed. Clippy on Rust 1.100.1 required `-A clippy::chunks_exact_to_as_chunks` for existing code with warnings denied. See [native LCD](docs/native-lcd.md) for the new commands and evidence. `out/package-audit.json` reports identical stock members and archive. `out/board-profile.json` reports the candidate and `flash_ready: false`. `out/board.json` at zero ticks has 153 register addresses, 58 matching startup transfers and delay arguments `[5, 5]`. Check the [README](README.md) for more scripts and the full survey.

## What the update and reset establish

The [board experiments](docs/board-profile.md#application-entry-and-usb-selection) verify all 16 selector values and 864 GRB bits. Build 746 requests HSI48 and preserves each of three seeded USB clock selections through scheduler entry. The independent image selects HSI48 explicitly, resets inherited USB state and clears pending interrupts in the model. The [storage experiment](docs/board-profile.md#storage-geometry-from-the-original-application) observed a 2 KiB stride, six paired-slot saves and different page encodings under synthetic bank configurations. The RAM rehearsal detected 298 incomplete block prefixes using the observed 64-byte transfer limit and ten incomplete page prefixes, booted twice and exactly restored the original model eleven times. The first unresolved boot question is which state the actual loader supplies to the application at 0x08007800. The update lacks that loader. The native lab uses placeholder USB IDs and leaves D+ disconnected by default. A separate simulated [USB attachment probe](docs/native-lcd.md#usb-state-at-startup) exercises the ARM driver. The 0x53 bank report is available only inside the new firmware. The [draft technical inquiry](docs/arturia-hardware-inquiry.md) has not been sent. The owner requested local research only. The [five-release comparison](docs/update-package.md#comparison-across-five-official-releases) confirms a common application base. The WRP cases in the RAM rehearsal model protection of the preceding 30 KiB with synthetic data only. Neither MCC acceptance nor physical WRP has been verified. The [ELF load check](docs/update-package.md#elf-load-ranges) now excludes the old ELF metadata segment below the application. The independent flat image is unchanged. The [warm handoff tests](docs/native-lcd.md#interrupt-priorities-and-sleep-at-handoff) cover opposite inherited IRQ priorities, sleep flags, stale PMA and oscillator readiness at the polling boundary. Ghidra project SMALL-WarmStart contains the current private ELF. Eight Python checks cover the private USB descriptors, MCC model matching and five local release archives.

The [package audit](docs/update-package.md) landed in `8211f56`. The local 49, 61 and 88 packages were identical 581,399-byte stored ZIPs. `info.json` declares `dfu`. The 61 uses USB `1C75:028C`, decimal product 652, member `Kle3_fw_2__fw1_2_1_746__2025_08_27.bin`. Each 64-byte header precedes the same 193,348-byte application. Only header offsets `0x02` and `0x3F` vary. The meaning of `0x01D9` at offset `0x0A`, update acceptance and erase semantics remain unresolved. The manifest alone cannot establish the transfer protocol.

[ApplicationImage](src/firmware/application_image.rs) checks the application SHA-256 before using any build-specific address. Keep that guard. Rebuild the evidence map for any other release.

```text
ZIP      c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93
Payload  c083043225fb6bd7fb4db5bf160b740bf8da7618781d892bbb41ecd41d4927f9
```

Addresses below are hexadecimal. Ranges exclude the end. [Memory constants](src/firmware/memory_layout.rs) and [routine labels](src/firmware/routines.rs) are the source of truth.

| Region or entry | Evidence and constraints |
| --- | --- |
| `08007800..08036B44` | Application. No loader image below this range. Declared upper limit `0803FFF7` overlaps modeled storage. Never infer free space from the slot limit. |
| `08008DC1` → `080085AC` | Stock Thumb reset vector and VTOR setup. Initial MSP `20024000`. VTOR `E000ED08` receives `08007800`. |
| `080354DC` → `20000004..2000166C` | Initialized data. BSS `20001670..2000D208`. Stock startup also runs 25 constructors. |
| `080081D4` → `08008238` → `0801540C` | Main, loop and scheduler. Interactive instrument uses 10 ms passes. Short board trace advances one tick per pass. |
| `08037000..08040000` | Synthetic flash tail. Six 1 KiB user slots at `0803C800..0803E000`. Guest also reads records at `0803E000`, `0803E800` and `0803F000`. Keep this entire tail out of the application. |

### Candidate board and reset checks

[Board evidence](docs/board-profile.md) favors **STM32G0B1** among the ST templates compared. Unicorn uses a Cortex-M0 instruction model. The earlier N32G455 label is unconfirmed. The following observations constrain the choice.

- Stock startup writes `40000000` twice. IRQ15 vector `0800841D` independently reads TIM2 DIER, SR and CNT when called with no pending events. IRQ8 and IRQ9 fit USB and DMA. IRQ30 is populated and the next word is zero. G0B0 reserves IRQ15. G0C1 could omit its unused IRQ31.
- GPIO D pull-ups cover PD0–PD6, PD8 and PD9. Under the G0B1 hypothesis, package variants must expose those pins if they are wired. Obtain independent evidence of the marking and board revision, ideally an existing service record or photo. The [ST datasheet](https://www.st.com/resource/en/datasheet/stm32g0b1kb.pdf) covers multiple variants.
- The stack fits 144 KiB SRAM. Both 256 and 512 KiB flash remain possible. The emulator supplies 256 KiB at `1FFF75E0`. This value is synthetic. The assumed 64 MHz timer input also needs independent confirmation.
- [Startup verifier](src/emulation/startup_probe.rs) exercises a 324-byte baseline image, 48 vector words, privileged entry with MSP or PSP selected and RAM prefilled with `A5` or `5A`. All four combinations reload MSP, mask configurable interrupts, set VTOR, copy eight bytes, zero 32 and preserve the remaining SRAM including the first word. The corruption test catches a changed initializer. VTOR is modeled as memory. Real vector dispatch, inherited clocks, watchdog state and loader handoff are open.

## Current milestone and next acceptance test

The [native display report](docs/native-lcd.md) covers the completed reset, bus, GPIO input and read-only diagnostic work. Use the same build shell as above and run the following commands.

```powershell
./build.ps1 run --locked -- lcd-trace
./build.ps1 run --locked -- native-lcd
./build.ps1 run --locked -- rehearse-install
./build.ps1 test --locked
rustfmt --edition 2024 --check firmware/native-firmware/src/main.rs
```

The new stock trace reconstructed 58 transfers from 2,107 data register writes. The 19,028-byte independent application produced the exact 1,024-byte RF waiting screen from reset. The cross-project peer compares both ARM images on every transaction. The latest run matched across 57 LCD changes including 44 animated changes. The peer also checked 57 MIDI note pairs and the soft lights. Totals depend on timing. The owner reported one prior recovery to stock after an earlier modified image failed to boot. A separate owner-coordinated [USB descriptor session](docs/hardware-validation.md#normal-and-update-mode-on-the-same-unit) confirmed normal, DFU-only and normal enumeration again on the same port without a device write.

The laboratory host reads short and full descriptors, assigns an address, selects a configuration and compares both read-only reports against direct callbacks. The model checks stall recovery, deferred addressing, reset and four clock or SPI fault cases. The default uses zero VID and PID placeholders. The [private build](docs/usb-identity.md) exercises a shared test ID, configuration strings and a local LCD fallback in Unicorn. Bulk tests cover backpressure, stale replies, pending IRQs, timeout, reconnect and reset during LCD rendering. The RAM-only rehearsal verifies two boots with MIDI and pad feedback and eleven stock restorations under a 2 KiB page assumption. A 4 KiB page would overlap the preceding region. Physical board identity, real exception delivery, physical USB, loader behavior and recovery remain open.

### Exact stock LCD reference

The stock UI framebuffer is `20008514..20008914`. A 128 × 64 frame has eight vertical pages. Byte index is `128 * (y / 8) + x` using integer division, bit `y % 8`, least significant bit at the top. The current hook interprets PB7 low as selected and PB4 high as data. The zero-tick trace recorded the following groups, with hex bytes and zero-based transfer indices.

| Transfers | Observed content |
| --- | --- |
| 0–6 | Seven command calls, `E2`, `A2`, `A1`, `C0`, `24`, `81 28`, `2F` |
| 7–30 | First complete frame |
| 31–33 | `A6`, `AF`, `40` |
| 34–57 | Second complete frame, the stock logo |

Each frame contains eight groups of three calls. For page `p` send command `B0 + p`, command `10 04`, then 128 data bytes. Keep the observed column offset. Stock presentation follows `0802C2A4 → 08009718 → 080095B8`. The stock decoder `startup_frame` expects both stock frames. Use `decode_frame` for a single custom frame. Preserve the stock transfer envelopes as regression evidence without assuming the custom boot needs identical artwork or exactly 58 calls.

## What the instrument model covers

See [architecture](docs/architecture.md) for ownership, [peripheral evidence](docs/peripheral-evidence.md) for register details and [hardware validation](docs/hardware-validation.md) for the original comparisons. `56461e8` and `4516f05` introduced the panel and peripheral paths. `3443b4e` and `6bfa617` added musical timing, settings, encoder history and virtual programs.

- **Model selection.** PC5/PC3/PC2 low/low/high selects 61 keys in the shared application. All low selected 49. This pin combination is an emulator input. Physical strap levels remain unmeasured. Keys use two contacts and 16 rows. The emulator supplies travel intervals.
- **Navigation.** Stock boot shows the version at about 1.7 simulated seconds and the program at 3.4. All 29 switch IDs reached press and release handlers. PB11–PB15 select rows. Soft keys are `3C–3F`, encoder push `40` and turn `41`. PC11 selects the main PC9/PC10 pair. Two virtual phases give one focus step. Use [Arp](examples/arp-navigation.json) and [Scale](examples/scale-navigation.json) for deterministic editor paths.
- **Ten rotary controls share nine history slots.** The guest refuses a tenth distinct control until an entry is older than 2,000 ms. At exactly 2,000 ms it still rejects. The rejected control depends on order. Check `encoder_rejections` before treating silence as a broken knob. Short intervals can accelerate values.
- **Lights and analog inputs.** The guest routes 28 switches and eight pads through 36 RGB objects. No encoder push lamp appears in that table. The preview adjusts brightness. Two alternating eleven-sample ADC banks model pads, pressure, pedal, wheels and nine faders. DMA completion and timing are synthetic. Check serial output separately from USB.
- **USB.** The virtual host operates at guest callback boundaries. Cable 0 is MIDI, 1 DINTHRU, 2 MCU/HUI and 3 ALV. In the default script DINTHRU notes reached serial TX and an ALV program request echoed on cable 0. No reply on cable 2 in that scenario leaves its intended mode open. Selected SysEx commands support DAW sessions, text, lights and program selection. No electrical bus or full host implementation exists.
- **Persistence.** Virtual reboot preserves completed deferred saves. Reset erases virtual state. Closing the lab discards it. The six 1,016-byte records use 493 indexed parameters. [User program tests](tests/user_programs.rs) exercise all slots. The creation fixture calls guest preparation and save routines directly. USB template upload remains unmapped.
- **Timing.** TIM15 supplies updates and TIM2 counts pulses and schedules compares. Guest code chooses deadlines and pitches. The model supplies callbacks. External sync was exercised with virtual MIDI clock. Compare callbacks two and three were absent from the recorded 13-script survey. Its 7,691 block entries and 89 of 91 named locations measure one workload, never a percentage of firmware understood.

### Physical comparisons already available

| Capture | Agreement | Still open |
| --- | --- | --- |
| USB | All 18 device bytes, 215 configuration bytes, eight jack names and the 17-byte identity reply | Identity cannot prove identical installed firmware. |
| Arturia Program, 201 events | Notes 36/37/96, pads 40/36 on channel 10, all 46 knob 1 CC74 values, CC73 sweep endpoints. One right then two left gave CC114 values `64 65 64 63 64 63`. | Velocity, pressure duration, ADC trajectories and physical detent timing differ or were inferred. |
| Personal Cantabile program, 272 events | Pad channel 16, two fader round trips, 28 knob values and CC114 `65 63` | Recreated only the observed subset using a virtual preset. No original preset export. |
| DAW Program | 166 knob messages matched with inferred steps and rounded timing. | Second sweep took 2,636 ms and lacked central CC116. The nine-slot boundary has no independent hardware confirmation. |
| Arp | User saw Up, 1/4, gate 5%. Six events match relative timing at 10 ms resolution, note order 65/60/65 and release velocity 64. | 30 BPM inferred from two-second spacing. Attack velocities differ. External clock and transport need independent captures. |

Replay comparisons use [physical_reference.rs](tests/physical_reference.rs) and [encoder_history.rs](tests/encoder_history.rs). Preserve fixture provenance. Record program, bank, cable, gesture order and timestamps for any future capture. Deriving inputs from a recording and matching that recording is useful regression evidence but leaves independent validation open.

## RackForge and SMALL

LITTLE is the compact character surface. SMALL is the graphical surface between LITTLE and the full web UI. Both share a host-owned menu, focus, draft edits and commands. RackForge renders responsive artwork, then encodes RGB888, big-endian RGB565 or mono pages. Keep color and layout independent of the device format. Only the KeyLab adapter requires 128 × 64 mono. The component system covers controls, text and password editing, feedback and pickup, soft keys, alerts, loading, synthesis, mixer, clips, sequencing, piano roll, velocity, automation and effects. A demo component does not guarantee a live plugin binding.

In the RackForge checkout start at `docs/architecture/small-surfaces.md` and `docs/architecture/little-surfaces.md`. Follow `crates/rackforge-surface-runtime/src/small/` for rendering, `apps/rackforge-desktop/src/web/small/controller/` for the adapter and `web/src/pages/settings/SmallOutputCard.tsx` for connection UI. Existing hardware MIDI and LED maps are under `hardware/controllers/arturia-keylab-essential-mk3/`.

```text
Desktop SMALL → local WebSocket /api/v1/small/controller → Rust adapter
             ⇄ loopback TCP 127.0.0.1:47861 ⇄ lab virtual cable
             ⇄ Unicorn mailbox ⇄ Rust ARM terminal ⇄ LCD, soft keys and encoder
```

- The **Custom Rust** tab owns the listener while in link mode. Bank toggles a RAM-only prototype while waiting. Use **Components** for isolated manual testing. Live views can change the running host. The stock application stays independent.
- [SMALL v1](docs/small-link.md) assumes a single trusted local peer. No authentication. Keep it on loopback. Hello negotiates four RGB keys, a push encoder, mono pages and up to 30 Hz. First Present uses sequence 1 and all pages. Later updates carry changed pages or lamps only. Poll collects gestures without repainting.
- The guest validates each complete packet, queues at most 32 gestures and distinguishes taps from 650 ms holds. One transaction is outstanding. The host times out after one second and the guest after two. Disconnect, invalid data or queue overflow must restore the waiting screen. Reconnect starts with a full frame and drops stale gestures.
- [Guest tests](tests/small_terminal.rs) cover the link locally. To exercise **both** repos without a window or device, build the peer here and run the ignored integration test in a configured RackForge build shell. Adjust the sibling path if needed.

```powershell
.\build.ps1 build --locked --example small_roundtrip
$env:KEYLAB_SMALL_PEER = "$env:LOCALAPPDATA\keylab61-lab\target\debug\examples\small_roundtrip.exe"
Set-Location ..\rackforge
cargo test --locked -p rackforge-desktop small_arm_roundtrip '--' --ignored --nocapture
```

The cross-project test uses an ephemeral port, exercises Studio, browser and FX pages, compares eight static frames with host output and checks reconnection. It is separate from the lab's regular tests.

## Remaining work after the LCD milestone

| Order | Work | Evidence required to close it |
| --- | --- | --- |
| 1 | Confirm hardware assumptions in parallel with offline work | Independent part and board identification, clock sources, pin routing, flash geometry, loader entry state and actual interrupt behavior. Record the source and confidence for each. |
| 2 | Add local inputs and light feedback | Verify the modeled GPIO scanning, debounce and encoder direction against independent physical evidence. Check the candidate PC6 waveform against the [stock DMA trace](docs/board-profile.md#led-data-path) and verify wiring independently. Compare raw events with the stock scripts and existing guest gesture tests. |
| 3 | Implement a device transport behind the terminal contract | Validate the simulated EP1 and EP2 pairs against an identified board. Exercise simultaneous events and independently scheduled traffic. Preserve musical MIDI independently of UI traffic. The TCP link is a development transport. |
| 4 | Close instrument and original-emulation gaps | Calibrate key travel, velocity, pads, pedal and faders. Check real clock and compare interrupts, LED driving, MCU/HUI and ALV routing, more display commands, user template transfer and unmapped parameters. Use matched replays plus independent physical evidence. |
| 5 | Determine installation feasibility separately | Establish a documented custom-image path, supported updater behavior, storage protection, backup and tested recovery for this exact unit before proposing any write. The stock package lacks the bootloader. Official update recovery cannot be assumed to recover a custom image. Keep `flash_ready` false while unresolved. |
| 6 | Extend RackForge integration | Once the firmware contract is stable, assess `rfcontroller` and `rfplugin` capabilities for discovery, dynamic actions, parameter feedback, live state and device profiles. Keep the host as the single menu owner. |

**When handing off again**, update the baseline commit, exact commands run, new measured observations, remaining assumptions and the first failing or missing acceptance test. Link any new evidence from the relevant focused document. Keep the private repository free of vendor firmware.

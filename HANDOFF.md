# MK3E-emulator · Engineering handoff

**Start here.** The next milestone is to make a separate Rust ARM application show the RackForge mark and **AWAITING CONNECTION** from reset through modeled GPIO and SPI writes. The same screen already works through the virtual mailbox. The physical keyboard has never run our code. **No custom update is ready to flash.**

Baseline [d69d198](https://github.com/kalexis1994/MK3E-emulator/commit/d69d198) on `main` in the private [MK3E-emulator](https://github.com/kalexis1994/MK3E-emulator) repo. The existing Windows checkout is named `keylab61-lab` alongside `rackforge`. A fresh clone can keep the GitHub name. The Cargo package and build cache still use `keylab61-lab`. RackForge integration baseline is `62d40c35` in the separate RackForge repo.

## Product direction and working agreements

- Target the black Arturia KeyLab Essential **61 mk3**. Keep the original application available as an independent reference. The longer-term goal is complete instrument control and deep RackForge integration, including plugins, while retaining useful keyboard behavior.
- Keep firmware, emulation and RackForge responsibilities separate. Finish the board and firmware work before expanding `rfcontroller` or `rfplugin`. Avoid unrelated changes in the sibling checkout.
- Use modular Rust with descriptive English identifiers, small files and explicit contracts. Keep screen rendering independent of transport and input processing. Preserve the native egui panel, 61 keys, four unnumbered light strips and lamp-colored labels and symbols.
- Respect the user's request to leave the desktop alone. Use headless commands. Nothing here requires the keyboard. Do not run `tools/identity-check` as part of a test, change device mode, send MIDI, edit presets or flash the instrument. Coordinate any future physical session with the user first. An attached keyboard can control a live DAW.
- Keep vendor files, raw captures, serial numbers, build products and generated reports out of Git. The curated regression fixtures are in [tests/fixtures](tests/fixtures). Save new local output under `out/`. Preserve unrelated working tree changes.

## Three execution paths

| Path | What actually runs | Current limit |
| --- | --- | --- |
| Original, `src/emulation` | Verified Arturia Thumb instructions in Unicorn, from reset through scheduler, UI and selected peripheral callbacks | Synthetic peripheral readiness, scan timing, DMA and interrupts. Delay and SPI routines are intercepted. |
| [Custom Rust](custom-firmware/src/main.rs), `19e2baf` | Independent `no_std` ARM application, native waiting screen, optional local menu and SMALL terminal | Two initial vector words, SVC yield and a virtual 4 KiB register page at `0x40000000`. On the candidate board this conflicts with TIM2. Keep this path as a working reference. |
| [Startup experiment](startup-probe/src/reset.s), `d69d198` | Independent Cortex-M reset code, [linker script](startup-probe/memory.ld) and Rust entry | Verification stops before the first Rust instruction. Interrupt handlers park. No peripheral drivers, host link or LCD output. |

**Frequent trap.** A successful virtual SMALL session, a matching vector layout and an exact reconstruction of the original ZIP are three different results. None tests bootloader acceptance or proves hardware compatibility.

## Reproduce the baseline

Use PowerShell 7 in this repo, stable Rust MSVC x64, Visual Studio C++ Build Tools, CMake and Python with pip. [rust-toolchain.toml](rust-toolchain.toml) requests `thumbv6m-none-eabi` and `llvm-tools-preview`. [build.ps1](build.ps1) configures Ninja, libclang and the external target directory. [build.rs](build.rs) compiles both standalone images. The reset probe goes through ELF and LLVM objcopy to preserve the flash load address of RAM initializers. Rebuild before using an existing executable.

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
.\build.ps1 clippy --locked --all-targets --no-deps '--' -D warnings
.\build.ps1 fmt --all '--' --check
rustfmt --edition 2024 --check custom-firmware/src/main.rs startup-probe/src/main.rs

$lab = "$env:LOCALAPPDATA\keylab61-lab\target\debug\keylab61-lab.exe"
& $lab package-audit
& $lab board-profile
& $lab board --ticks 0
& $lab disassemble initialize_panel --count 48
& $lab replay examples\arp-navigation.json --output out\arp
& $lab replay examples\virtual-usb.json --output out\virtual-usb
```

The baseline has 46 passing tests. `out/package-audit.json` reports identical stock members and archive. `out/board-profile.json` reports the candidate and `flash_ready: false`. `out/board.json` at zero ticks has 153 register addresses, 58 matching startup transfers and delay arguments `[5, 5]`. Check the [README](README.md) for more scripts and the full survey.

## What the update and reset establish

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
- [Startup verifier](src/emulation/startup_probe.rs) exercises a 320-byte baseline image, 48 vector words, privileged entry with MSP or PSP selected and RAM prefilled with `A5` or `5A`. All four combinations reload MSP, mask configurable interrupts, set VTOR, copy eight bytes, zero 32 and preserve the remaining SRAM including the first word. The corruption test catches a changed initializer. VTOR is modeled as memory. Real vector dispatch, inherited clocks, watchdog state and loader handoff are open.

## Next engineering task · from reset to the RackForge screen

**Begin with a stock trace.** Read [hardware hooks](src/emulation/hardware_hooks.rs), [peripheral readiness](src/emulation/peripheral_registers.rs), [panel decoding](src/display/panel_transfer.rs) and [firmware map](docs/firmware-map.md). The current hook intercepts `WRITE_SPI` at `08012C08`, reads R1 and R2 as pointer and length, samples GPIOB, then returns success. `DELAY` is also skipped. The trace gives the intended transfers at this call boundary. It cannot establish bus timing, pin multiplexing or even the exact LCD controller.

1. Add a focused, opt-in headless trace of RCC, GPIO and SPI initialization. Record address, value, width, PC and order, separating synthetic changes from guest writes. Start from `INITIALIZE_PANEL` at `08009624`. Trace the reset pin, chip select, data/command line and delays relative to each transfer. Inspect the SPI handle and port configuration before choosing a bus or alternate function. The existing SPI1 access alone is insufficient.
2. Add a separate test for the original SPI send routine with a bounded peripheral model. Capture actual data register writes, ready/busy state and GPIO transitions. Preserve the existing fast hook for normal regressions. Compare the reconstructed byte stream against `board --ticks 0`. Include missing-ready and malformed transfer cases with deterministic timeouts.
3. Preserve the isolated reset checks. Add a separate execution mode that continues past the Rust checkpoint with only the required peripheral model. Establish the clock tree, GPIO and SPI contract from evidence. Keep driver code small and bounded. A native waiting screen should require neither a host nor a virtual SVC or mailbox.
4. Share the portable pieces of [waiting.rs](custom-firmware/src/waiting.rs), [lcd.rs](custom-firmware/src/lcd.rs) and the font. Separate dimensions from the mailbox layout. Generate the screen in Rust. Keep the stock logo out of the custom build.
5. **Acceptance test** — boot from the custom reset vector, collect writes at the modeled bus, group command/data transfers, call `decode_frame` and compare every one of the 1,024 bytes with `CustomFirmware::power_on()?.display().bytes()` before a host connects. Verify both initial stack modes, reset reproducibility and a bounded failure on a stalled bus. Keep the isolated reset, stock navigation and SMALL tests green. A screenshot alone cannot detect transfer ordering errors.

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

In the RackForge checkout start at `docs/architecture/small-surfaces.md` and `docs/architecture/little-surfaces.md`. Follow `crates/rackforge-surface-runtime/src/small/` for rendering, `apps/rackforge-desktop/src/web/small/keylab/` for the adapter and `web/src/small/KeyLabLink.tsx` for connection UI. Existing hardware MIDI and LED maps are under `hardware/controllers/arturia-keylab-essential-mk3/`.

```text
Desktop SMALL → local WebSocket /api/v1/small/keylab → Rust adapter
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
| 2 | Add local inputs and light feedback | Scan the four context keys and encoder, debounce, handle release and held states, verify direction and lamp order. Compare raw events with the stock scripts and existing guest gesture tests. |
| 3 | Implement a device transport behind the terminal contract | Define USB endpoints, framing, buffering, time budget and recovery. Exercise partial frames, backpressure, disconnect and reconnection in simulation. Preserve musical MIDI independently of UI traffic. The TCP link is a development transport. |
| 4 | Close instrument and original-emulation gaps | Calibrate key travel, velocity, pads, pedal and faders. Check real clock and compare interrupts, LED driving, MCU/HUI and ALV routing, more display commands, user template transfer and unmapped parameters. Use matched replays plus independent physical evidence. |
| 5 | Determine installation feasibility separately | Establish a documented custom-image path, supported updater behavior, storage protection, backup and tested recovery for this exact unit before proposing any write. The stock package lacks the bootloader. Official update recovery cannot be assumed to recover a custom image. Keep `flash_ready` false while unresolved. |
| 6 | Extend RackForge integration | Once the firmware contract is stable, assess `rfcontroller` and `rfplugin` capabilities for discovery, dynamic actions, parameter feedback, live state and device profiles. Keep the host as the single menu owner. |

**When handing off again**, update the baseline commit, exact commands run, new measured observations, remaining assumptions and the first failing or missing acceptance test. Link any new evidence from the relevant focused document. Keep the private repository free of vendor firmware.

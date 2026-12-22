# MK3E emulator

Offline Rust emulator for the Arturia KeyLab Essential 61 mk3, build 746.
It executes Thumb instructions in Unicorn and reconstructs LCD transfers.
The keyboard can stay unplugged.

The [standalone firmware](https://github.com/kalexis1994/MK3E-firmware)
owns the ARM sources, build profiles and release pipeline.
[Download experimental .kle3 packages](https://github.com/kalexis1994/MK3E-firmware/releases)
there. The emulator keeps a pinned Git submodule in `firmware/` so a new
firmware release cannot silently change a replay.

## Get the emulator and its guest

```sh
git clone --recurse-submodules https://github.com/kalexis1994/MK3E-emulator.git
cd MK3E-emulator
```

For an existing checkout run `git submodule update --init --recursive`
after pulling. GitHub's source ZIP omits submodule contents.
To test a different guest, check out the desired revision inside
`firmware/` and run the emulator checks. Record the new submodule pointer
only after reviewing the results and the expected image fingerprints.

Install rustup, Visual Studio C++ build tools, CMake and Python on Windows.
The default firmware comparison and SMALL boot tests expect the owner's
official 1.2.1 package installed by MIDI Control Center. This repository
contains no vendor image. The standalone firmware build works without it.

## Current controller workflow

Use [0.0.17 display DMA](docs/small-dma.md) with the dedicated 61-key
controller. Launch `../rackforge/dist/windows-x86_64/rackforge.exe`.
Desktop connects automatically and starts in **Session**. Change the view
under **Controllers → Package → Display source**. Musical inputs and
parameter mappings stay live even in **Components**. Close Desktop before
running standalone USB diagnostics. Replace the executable at this same
path on the next build and keep the local profiles beside it.

* `firmware/native-firmware/src` contains the on-device drivers and USB protocols.
* [Build profiles](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/build_support/small_profile.rs) select cumulative firmware features.
* [Reviewed releases](src/firmware/package_audit/small_midi/releases.rs) bind package names to firmware fingerprints.
* `src/emulation/native_lcd` exercises the actual ARM image.
* `tools/small-midi` provides standalone diagnostics and legacy protocol fixtures. Desktop supervises the Arturia .rfcontroller, which owns USB in the sibling rfcontroller-arturia-keylab-essential-mk3 repository.
* `tests/fixtures` holds portable measurements. Local captures and firmware stay outside Git.

Run `./verify-small.ps1` for offline checks of the default guest, the bridge
and both DMA boot patterns. The script restores the previous profile and
never exports a package. Use `-SavePreviews` to write optional LCD captures.

### Earlier milestones

The [Rust startup display](docs/rust-splash.md) ran inside the stock application on a physical KeyLab Essential 61 mk3. The subsequent [standalone SMALL MIDI firmware](docs/small-midi.md) booted on that keyboard and acknowledged 24 live LCD frames from a Rust host.

The [SMALL panel API](docs/small-panel.md) extends this link with soft-key gestures, encoder events, RGB indicators and volatile settings. The host watches panel.txt for changes while linked.

The [0.0.11 surface profile](docs/small-surface.md) adds 29 switch contacts, 36 lamp outputs, USB diagnostics and live lighting and button assignments in surface.txt.

## Replay Update offline

Run `./build.ps1 run --locked -- entry-observations --output out/boot-evidence` with the original package to check [first-instruction and reset evidence](docs/entry-observations.md) in Unicorn.

Run `./build.ps1 run --locked -- replay-update` for the [USB and DFU model](docs/update-replay.md). This command needs neither an installed package nor a connected device. Add `--captures out` on the original capture PC to compare each modeled DFU reply with the recorded events.

## Read the idle Update state on Windows

See the [standalone DFU reader](docs/dfu-idle-reader.md) for the two verified read-only commands. The reader requires the tested Arturia driver and a single KeyLab already in Update with MCC closed. Use the portable tests for offline work.

## Inspect the update container

The [DFU read map](docs/dfu-read-map.md) separates live public reads from historical MCC status replies. Run `python tools/dfu_timing.py` to compare the captured waits offline.

Run `./build.ps1 run --locked -- package-audit` to compare the installed 1.2.1 package with the virtual guest and verify an in-memory reconstruction of the original archive. The command writes a JSON report only. See the [update package study](docs/update-package.md) for the observed layout and remaining hardware gaps.

## Check the board profile and ARM reset

Run `./build.ps1 run --locked -- board-profile` to trace the stock timer interrupt, compare three application entry states, check 16 matrix selections and decode all 36 LED slots. The [board profile](docs/board-profile.md) explains what the original firmware reveals about USB clock selection and the missing loader. The build uses `llvm-tools-preview` from the pinned Rust toolchain. The report in `out/board-profile.json` also checks the original application's virtual program saves and page conversions under three candidate memory configurations. The command has no device access.

## Native LCD and diagnostic experiments

Run `./build.ps1 run --locked -- port-pulse` to replay the [RF 07 guest](docs/port-pulse-trial.md) in Unicorn. The physical attempt returned to MCU Flash. The owner restored the official application.

See [USB port observation](docs/usb-port-edges.md) for the Windows pre-enumeration calibration, archived timing limits and simulated connection pattern.

Run `./build.ps1 run --locked -- early-entry` for [RF 06](docs/early-entry.md). It traces the first instruction, verifies a stackless SRAM record and checks earlier probes with all peripherals unmapped. Hardware entry is still unknown.

Run `./build.ps1 run --locked -- usb-entry` to exercise the [RF 05 USB entry marker](docs/usb-entry-trial.md) offline. The physical unit returned to MCU Flash twice, including on an ordinary power cycle. Official recovery succeeded. Keep the failed experiment archived.

Run `./build.ps1 run --locked -- gpio-display` to reconstruct the [RF 04 diagnostic](docs/gpio-display-trial.md) from emulated display pin transitions. The physical attempt ended in MCU Flash and the owner restored 1.2.1. The archive is retained for offline analysis only.

Run `./build.ps1 run --locked -- entry-signal` to compare the [independent pad signal](docs/entry-signal.md) with the stock LED encoder offline. The report separates the owner's stock MIDI observation from simulated reset execution. The [physical 0.0.3 trial](docs/entry-signal.md#physical-result) ended in update mode and required official restoration. Do not reinstall it.

Run `./build.ps1 run --locked -- diagnose-boot --output out/diagnostics` for an offline comparison of 16 native boot paths. [Boot diagnostics](docs/boot-diagnostics.md) explains how to distinguish missing LCD activity from missing USB attachment, compare a local build with the two archived trial hashes and observe an owner-coordinated power cycle separately.

Run `./build.ps1 run --locked -- lcd-trace` to trace the original SPI routine. Then run `./build.ps1 run --locked -- native-lcd` to boot the independent ARM image, compare the RF screen and exercise a simulated USB host on EP0, SMALL on EP1 and keyboard MIDI on EP2. Run `./build.ps1 run --locked -- rehearse-install` for the RAM-only page, boot and restoration checks. See [Native LCD and SMALL](docs/native-lcd.md) for the tests, diagnostics and hardware assumptions. For the local ARM and Windows import reports see the [Ghidra check](docs/update-package.md#ghidra-cross-check). For the five official archives and the simulated write protection checks, see [release history](docs/update-package.md#comparison-across-five-official-releases). This experiment runs in Unicorn only. It produces a PNG and JSON report under `out/`. There is no installable custom update.

## Try the native keyboard

Double-click **OpenNativeLab.cmd** or run `./build.ps1 run --locked -- gui --native`. While waiting for SMALL, hold the main encoder or Enter to see the [simulated flash map](docs/usb-identity.md). Release it to return. Click keys for virtual MIDI notes and pads for host LED feedback. The four screen lamps follow RackForge SMALL. See [music and lights](docs/native-lcd.md#music-and-lights) for the supported inputs and limits. The lab keeps MIDI local and produces no audio.

## Open the lab

Double-click **OpenLab.cmd**. The **Arturia 1.2.1** tab boots a fresh processor and displays the LCD transfers from the original application. Wait for the Arturia Program screen. The clock shows simulated time. The last input in the session panel comes from the firmware's input handlers.

Choose **Custom Rust** to run the independent ARM guest. Switching away from Custom Rust releases the virtual cable. The original firmware and the standalone menu retain their own state. The desktop lab still opens the installed Arturia package for the stock tab and scene editor. Use `gui --custom` to start on the new tab.

## Custom Rust

The ARM image draws its own RackForge monogram and **AWAITING CONNECTION** on boot. The physical controller connects automatically. Emulator diagnostics use the separate local emulator connection. Closing it restores the native screen. See [SMALL link v1](docs/small-link.md) for packet details.

Start with **Components** for an isolated test. Press 4 in Studio, rotate the encoder to Parametric EQ, press it and try the four illuminated soft keys. The LCD follows the selected SMALL source. **Session**, **Live mixer**, **Live clips**, **Patterns** and **Master FX** can change the live host. Left/Right turn the dial, Enter presses it, 1 through 4 press the corresponding keys and Esc maps to 4 while linked. Hold a key for 650 ms to send its long gesture.

### Standalone menu

While waiting, press **Bank** or **B** for the local prototype. Press it again to return to link mode. Turn the encoder to select MIDI channel, octave or tempo. Push to edit, turn to adjust, then push again to save in RAM. The four keys below either display follow the labels on the last line.

| Input | Overview | Editor |
|---|---|---|
| Left / Right or encoder | Previous / next row | Decrease / increase |
| Enter or encoder push | Edit | Save |
| 1 or Esc | First row | Cancel |
| 2 and 3 | Previous and next | Decrease and increase |
| 4 | Edit | Save |
| P or Prog | First row | Cancel and go to first row |

These values only exercise the menu. MIDI, sound, key scanning and persistence are outside this prototype. Reboot and Reset both restore the defaults in the custom tab. See [the virtual board](docs/architecture.md#custom-arm-guest) for the runtime boundary.

## Arturia controls

![Stock program screen](out/instrument.png)

1. Hold **Arp** for about one second to open the parameter editor.
2. Turn the main encoder one step right to focus Mode. Click the silver encoder to edit. Turn right again to select Down. Click the silver encoder to confirm.
3. Use the buttons below the LCD to select a page or return. Hold **Scale** or **Chord** to explore the other editors.

| Virtual control | Mouse | Computer keyboard |
|---|---|---|
| Main encoder | Scroll over the knob, drag up or right to increase, down or left to decrease, or click the step buttons | Left and Right arrows |
| Encoder switch | Click the knob | Enter, including held presses |
| Context buttons | Click the four light strips below either LCD, from left to right | 1–4. Esc also sends button 1 |
| Prog, Arp, Chord, Scale | Click or hold | P, A, C, S |
| Hold, Bank, MIDI Ch, Tap | Click or hold | H, B, M, T |
| Other switches | Click or hold their labels | Use the mouse |

**Save LCD** exports the latest frame. **Reboot** restarts the processor and retains saved virtual settings. **Reset** starts an erased session. Closing the lab discards its in-memory settings. The black 61-key chassis is drawn with native egui controls. Its layout follows the [KeyLab Essential control panel](https://dl.arturia.net/products/keylab-essential-61-mk3/manual/keylab-essential-61-mk3_Manual_1_0_0-cheatsheet_EN.pdf). Both views share the same LCD buffer, four screen switches and encoder. The LCD uses a preview palette. The 36 lamp colors come from firmware objects with brightness adjusted for legibility.

Click toward the front of a key for higher velocity. Hold a pad and move the pointer vertically to vary pressure. Drag or scroll the nine knobs, faders and wheels. Pitch returns to center on release. The firmware processes the simulated contacts, encoder phases and ADC samples. Watch **Serial MIDI** for outgoing bytes. Some buttons produce MIDI without a visible LCD change. The emulator generates no audio and never forwards MIDI to physical devices.

![Editing Mode in the original Arp menu](out/arp-edit.png)

## Replay a panel session

Run the commands in the build section to capture [Arp navigation](examples/arp-navigation.json) and [Scale navigation](examples/scale-navigation.json). The replay command writes one PNG at power-on and after each gesture. The adjacent `replay.json` includes elapsed time, display revision and the events actually handled by the firmware. Each event records the scan number, action, decimal control ID and signed value. Use `gui --replay` to continue an example interactively.

A script is a JSON array of up to 512 actions. Button names match the snake case spelling of [PanelButton](src/emulation/panel_inputs.rs). Times round up to the next 10 ms scan. A wait or press can last up to 30 seconds. Press includes a 160 ms pause after release. A signed turn takes up to 64 steps and includes 12 settling scans. Use down and up with explicit waits for overlapping contacts.

```json
[
  {"action":"wait","milliseconds":3700},
  {"action":"down","button":"chord"},
  {"action":"wait","milliseconds":900},
  {"action":"up","button":"chord"},
  {"action":"wait","milliseconds":160},
  {"action":"turn","detents":1}
]
```

## Inspect the firmware response

Try [key contacts](examples/keybed.json), [encoders and lamps](examples/knobs-and-lights.json) and [analog inputs](examples/analog-inputs.json). Insert waits after contact changes to let the firmware process them. Each replay snapshot includes the current `lights_rgb` and optional `usb_descriptor`, plus `serial_midi` and `usb_midi` transfers since the previous snapshot.

The [virtual USB session](examples/virtual-usb.json) connects an emulated host, requests identity, selects the DAW program, writes two lines and sets two lights. Continue playing in the GUI or inspect the MIDI packets in `out/virtual-usb/replay.json`. Reset returns to standalone operation with erased virtual settings.

The [port comparison](examples/usb-ports.json) sends identical requests through the four MIDI cables. A `connect_usb` snapshot includes the firmware port names in `midi_ports`. For a USB action choose `midi` (default), `din_thru`, `mcu_hui` or `alv` in the `cable` field. Note and control messages use channels 1 through 16. The response can arrive on a different cable.

![Guest LCD and lights after host messages](out/virtual-usb-session.png)

The [physical comparison](docs/hardware-validation.md) covers the USB descriptors, identity reply, a [panel performance](examples/physical-panel.json) and a [timed arpeggio](examples/physical-arp.json). The [power cycle](examples/remember-bank.json) restores the program and pad bank. Look for `erased_flash_pages` in each snapshot to locate deferred saves. A `power_cycle` resets elapsed time and USB connectivity.

The [user program example](examples/user-program.json) creates Studio in virtual user slot 1, selects it through USB and checks it after reboot. Use `store_user_program` with a slot from 1 to 6 and a name of 1–17 printable ASCII characters. Optional `encoder_cc`, `knob_cc` (nine), `fader_cc` (nine), `pad_channel` (1–16) and `pad_notes` (16, bank A then B) override the Arturia defaults. Use seven-bit CC and note numbers. Select a stored program with `{"action":"usb","message":{"request":"user_program","slot":1}}` after connecting USB. The other requests are `arturia_program` and `daw_program`. Closing the lab or resetting it discards all virtual programs.

The [DAW sweep](examples/daw-control-sweep.json) exercises the nine history slots shared by ten rotary controls. If a phase is rejected, the snapshot includes `encoder_rejections` with the ID and age of every occupied slot. See [hardware comparisons](docs/hardware-validation.md) for the passive DAW recording and the [custom panel replay](examples/custom-panel.json).

The [clock example](examples/arp-clock.json) switches from internal timing to the virtual host. Use `clock_pulses` for 1–360 pulses at 30–300 BPM on the main cable. Individual `start`, `continue`, `timing_clock` and `stop` requests advance no simulated time on their own.

Run `survey` to log the first appearance of translated block addresses per gesture in `out/survey.json`. See [peripheral evidence](docs/peripheral-evidence.md) for the observations, separate physical identity check and open questions. The optional probe in `tools/identity-check` is a separate Rust package. The lab and test suite never launch it.

## Edit a custom scene

Select **Scene editor** to pause the keyboard and open [the example scene](examples/velvet-keys.json). Drop a scene onto the launcher or choose **Open** in the editor. Press **Ctrl+Enter** to render and **Save as** to keep your own JSON file. The editor writes verified snapshots under `out/`. Keep source scenes elsewhere.

- Switch between **Scene** and **Startup** to compare the custom render with the boot logo.
- Hover over a pixel to inspect its byte and bit. Choose a routine to inspect the first sampled register values, call count and a window of Thumb instructions. Listings can extend into neighboring code or data.
- Each render starts a fresh processor. Scene logic lives outside the firmware. Editing a scene never changes the package or the keyboard.

![Native editor](out/lab-preview.png)

## Build and verify on Windows

Use PowerShell 7, Rust stable MSVC x64, Visual Studio C++ Build Tools, CMake and Python 3 with pip. The build script installs Ninja and libclang under the per-user lab directory on first use. Rust links Unicorn and Capstone into the application. Python is only used for build tools.

```powershell
.\build.ps1 build --locked
.\build.ps1 test --locked
.\build.ps1 clippy --all-targets --locked
cargo fmt --check
$lab = "$env:LOCALAPPDATA\keylab61-lab\target\debug\keylab61-lab.exe"
& $lab gui
& $lab replay examples\arp-navigation.json --output out\arp
& $lab replay examples\scale-navigation.json --output out\scale
& $lab gui --replay examples\scale-navigation.json
& $lab replay examples\virtual-usb.json --output out\virtual-usb
& $lab gui --replay examples\virtual-usb.json
& $lab replay examples\usb-ports.json --output out\usb-ports
& $lab replay examples\physical-panel.json --output out\physical-panel
& $lab replay examples\physical-arp.json --output out\physical-arp
& $lab replay examples\remember-bank.json --output out\remember-bank
& $lab replay examples\arp-clock.json --output out\arp-clock
& $lab replay examples\custom-panel.json --output out\custom-panel
& $lab gui --replay examples\user-program.json
& $lab replay examples\daw-control-sweep.json --output out\daw
& $lab survey examples\arp-navigation.json examples\scale-navigation.json examples\knobs-and-lights.json examples\keybed.json examples\analog-inputs.json examples\virtual-usb.json examples\usb-ports.json examples\physical-panel.json examples\remember-bank.json examples\arp-clock.json examples\physical-arp.json examples\daw-control-sweep.json examples\user-program.json
& $lab gui --scene examples\velvet-keys.json
& $lab render --scene examples\velvet-keys.json
& $lab board --ticks 128
& $lab boundary
& $lab map
& $lab disassemble send_pages --count 30
& $lab disassemble 0x0802C594 --count 28
```

The build cross-compiles the embedded guest with the Rust target `thumbv6m-none-eabi` declared in `rust-toolchain.toml`. If needed, run `rustup target add thumbv6m-none-eabi`. Run `.\build.ps1 test --locked --test custom_firmware` to check the guest without an installed Arturia package. Format the standalone guest using `rustfmt --edition 2024 firmware/custom-firmware/src/main.rs`.

The launcher reuses the debug binary. Rebuild after changing Rust code. Build products are outside OneDrive. The CMake toolchain copies Unicorn's static archive alias on Windows because creating a symlink can require additional privileges.

Use `--firmware PATH` to select another copy of the same package and `--output DIRECTORY` to change the output folder. Firmware integration tests look at the default installation or the `KEYLAB_FIRMWARE` environment variable. Run `.\build.ps1 test --lib` and `.\build.ps1 test --test scene_contract` without firmware.

## Declare a display

```json
{
  "layers": [
    {"draw":"clear", "lit":false},
    {"draw":"text", "x":2, "y":1, "font":"large", "text":"KeyLab"},
    {"draw":"line", "x":0, "y":18, "to_x":127, "to_y":18},
    {"draw":"rectangle", "x":1, "y":26, "width":126, "height":12},
    {"draw":"pixel", "x":127, "y":63, "lit":true}
  ]
}
```

Layers execute in order. Coordinates start at the top left and cover x 0–127 and y 0–63. Fonts are `small` (11 px) and `large` (15 px). The editor accepts up to 256 layers, 1–64 printable ASCII characters per string and rectangles of at least 2 × 2 pixels. Firmware clipping applies to text.

The scene format replaces the prototype's positional arrays. The [architecture guide](docs/architecture.md) describes the module boundaries. The [firmware map](docs/firmware-map.md) records observed behavior and assumptions.

## License

This project's original code is licensed under the [GNU General Public
License, version 3 only](LICENSE) (`GPL-3.0-only`). Third-party dependencies
retain their respective licenses. This project is distributed without warranty.

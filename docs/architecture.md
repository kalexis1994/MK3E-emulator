# Architecture

The main Cargo package contains a library for repeatable experiments and a binary for human interaction. The library has no window or command-line dependencies in its public API.

```mermaid
flowchart TD
    CLI[Command line] --> Runner[Display harness]
    UI[Native scene editor] --> Runner
    UI --> Inspect[Disassembly and address map]
    CLI --> Replay[Gesture replay]
    CLI --> Survey[Execution survey]
    Survey --> Replay
    Replay --> Input[Contacts, phases, ADC and virtual USB]
    Live --> Feedback[Guest lighting and MIDI]
    Feedback --> Keyboard
    Keyboard[Interactive keyboard] --> Input
    Input --> Live[Persistent instrument]
    Live --> Reset
    Live --> Peripherals
    Live --> Clock[Timed task scheduler]
    CLI --> Board[Board simulation]
    Board --> Clock
    Board --> Reset[Reset sequence]
    Runner --> Reset
    Reset --> CPU[Cortex-M processor]
    Firmware[Verified application image] --> CPU
    Firmware --> Inspect
    Board --> Peripherals[Peripheral registers]
    CPU --> Hooks[Hardware hooks]
    Hooks --> Bus[Panel transfers]
    Bus --> Frame[Framebuffer]
    Frame --> Keyboard
    Frame --> Preview[PNG and pixel inspector]
    Hooks --> Trace[Execution trace]
```

## Where a change belongs

| Intention | Source |
|---|---|
| Select and validate a firmware payload | `firmware/application_image.rs` |
| Name a new code address once for inspection and tracing | `firmware/routines.rs` |
| Document a data pointer, memory region or register | `firmware/memory_layout.rs` |
| Inspect Thumb code or export the map | `firmware/disassembly.rs`, `firmware/address_map.rs` |
| Map memory, start execution or call a guest routine | `emulation/cortex_m.rs` |
| Check the reset sequence and display object graph | `emulation/reset_sequence.rs` |
| Prepare and save an offline slot using guest routines | `emulation/user_program.rs`, `emulation/settings_flash.rs` |
| Trace full encoder history and advance the performance counter | `emulation/encoder_history.rs`, `emulation/performance_timer.rs` |
| Model a peripheral response | `emulation/peripheral_registers.rs` |
| Capture GPIO and SPI activity | `emulation/hardware_hooks.rs` |
| Run a short initialization trace | `emulation/board.rs` |
| Keep a processor alive and advance the scheduler | `emulation/instrument.rs`, `emulation/scheduler.rs` |
| Recover switch wiring and supply active-low GPIO inputs | `emulation/panel_inputs.rs` |
| Observe the input events dispatched by the firmware | `emulation/panel_events.rs` |
| Define gestures and export a sequence of LCD snapshots | `emulation/gesture.rs`, `panel_replay.rs` |
| Lay out the 61-key deck and the enlarged LCD | `interface/instrument/surface.rs`, `interface/instrument/panel.rs` |
| Draw live switches, legends and the shared encoder | `interface/instrument/controls.rs`, `interface/instrument/backlight.rs`, `interface/instrument/encoder.rs` |
| Sample dual contacts and quadrature | `emulation/key_matrix.rs`, `emulation/encoder_matrix.rs` |
| Drive the tempo source and compare callbacks | `emulation/musical_clock.rs` |
| Model data pages and power cycles | `emulation/settings_flash.rs`, `emulation/instrument.rs` |
| Feed analog banks and observe light objects | `emulation/analog_inputs.rs`, `emulation/panel_lights.rs` |
| Capture serial DMA and emulate USB host exchanges | `emulation/midi_output.rs`, `emulation/virtual_usb.rs`, `emulation/usb_descriptors.rs`, `emulation/usb_midi.rs` |
| Compare block entry observations across sessions | `firmware_survey.rs`, `emulation/execution_trace.rs` |
| Play piano keys, pads, wheels, knobs and faders | `interface/instrument/keybed.rs`, `interface/instrument/performance.rs` |
| Display session status and shortcut hints | `interface/instrument/session.rs` |
| Combine mouse and keyboard holds | `interface/instrument/input_state.rs` |
| Declare and validate a new drawing operation | `display/scene.rs` |
| Translate an operation into firmware calls | `emulation/display_harness.rs` |
| Validate page order or decode pixels | `display/panel_transfer.rs`, `display/framebuffer.rs` |
| Edit scenes, inspect pixels or browse routines | `interface/scene_editor.rs`, `interface/display_inspector.rs`, `interface/routine_browser.rs` |

Paths are relative to `src/`. Each drawing operation has a typed variant with named fields. Match arms in validation and execution make missing behavior visible to the compiler. When extending the lab, keep register conventions inside the emulation layer. Use names that explain the physical action or the observation.

## Custom ARM guest

`build.rs` invokes rustc for `thumbv6m-none-eabi` on [the no_std entry point](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/custom-firmware/src/main.rs). The linker writes a flat binary with the initial stack and Thumb reset vectors. All mutable guest state is on the stack. The desktop build embeds this image separately from the verified Arturia application. A dedicated Unicorn instance starts at the reset vector and yields on SVC after each frame. The emulator limits execution to 500,000 instructions per frame.

The [virtual board contract](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/custom-firmware/src/board_layout.rs) exposes button levels, a wrapping millisecond clock, signed encoder steps, four RGB outputs, 1,024 LCD bytes in vertical pages and two bounded packet windows. The CPU renders the native waiting screen and optional standalone menu. For [SMALL link v1](small-link.md) it interprets gestures, validates complete frames and commits LCD pages. RackForge Desktop owns the connected menus and rendering. The addresses and SVC convention are specific to this emulator. This binary has no physical board drivers and is unsuitable for installation on the keyboard.

## Session boundaries

The instrument keeps one CPU and its RAM through each powered session. A power cycle copies the non-executable data region to a fresh CPU. Reset starts a new session from the verified package. Host gestures change GPIO inputs, contact timing or analog samples. An optional virtual USB host delivers messages through guest callbacks. Menu paths and edit states belong to the guest. Each new SPI frame must contain eight complete pages. The renderer keeps the most recent LCD and only replaces its texture on a new revision. The desktop view latches taps for at least 60 simulated milliseconds and caps catch-up at ten scans per repaint. Replay advances the same model without a wall clock.

The live event log keeps the latest 256 handler calls. Replay drains it after each action. The scene editor executes its own isolated display harness and cannot change the paused instrument.

## Verification

`tests/instrument_navigation.rs` checks LCD bytes through an Arp edit, both handler events for each switch and simultaneous contacts. The native app test in `interface/instrument/navigation_tests.rs` sends synthetic egui mouse, wheel and keyboard events through the actual panel and checks firmware handler order and return to the home screen.

[Peripheral evidence](peripheral-evidence.md) describes the model boundaries. `tests/performance_inputs.rs` checks key contacts, pressure, wheels, faders, encoder routing and lighting. `tests/usb_round_trip.rs` checks the virtual host against guest responses. The [hardware checks](hardware-validation.md) compare USB and gesture outputs against independent captures. Physical MIDI access is isolated in a separate package under `tools/identity-check`.

The tests under `tests/` separate the scene contract from firmware-dependent runs. The reference hashes cover the boot image, concatenated initialization bytes and the example frame from the previous emulator. Both the board and isolated harness must also produce identical typed startup transfers. Those checks establish agreement between software paths. A physical panel capture is still needed for an independent comparison.

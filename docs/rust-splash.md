# Rust startup display on the KeyLab Essential 61 mk3

This experiment uses the stock 1.2.1 build 746 archive as its only input. The earlier RF TEST graphic is absent. The original logo in flash is byte-identical. A new Rust routine draws **RF RUST** and **TICK XXXX** in the first eight rows of the startup frame. XXXX is a single hexadecimal sample of the low 16 bits of the running firmware tick counter. It can repeat across boots.

## Offline checks

Run `./build.ps1 test --locked --lib rust_splash` to exercise the complete build in memory. The `rust-splash --output out/rust-splash-61` CLI command also writes a private package, preview and JSON report. It refuses to overwrite an existing package. The ARM build is pinned by digest. Review toolchain changes before updating the recorded digest.

- Only the 61-key member changes. Its 64-byte header records the new length and additive sums. A single four-byte call in the existing program changes. The renderer occupies 540 additional bytes in the same last page, leaving 672 bytes unused. The 61-key member totals 193,952 bytes.
- The guest calls the original display presenter synchronously. It restores the first RAM page and stack pointer on return. The 64-byte stack frame moves the source of 16 short commands. The trace comparison checks their contents, the remaining seven pages and every original instruction address through the USB attachment point.
- With initial ticks 0 and 0x9A7B, the ARM guest displays 000C and 9A87. The emulator models two six-tick delays. Hardware can display another value. After 370 scans and a MIDI identity request, the stock and experimental guests agree on screen content and USB identity.
- The USB monitor compares the member selected from the exact experimental archive. It observes data on the wire. It cannot read back flash or identify the running code from the version number. The LCD observation is a separate part of the evidence.

The experiment does not replace the bootloader or the original reset and initialization routines. It does not establish that a standalone RackForge application will start. Keep firmware, raw captures and MCC logs private.

## Physical result

The owner read **RF RUST TICK 0010** and confirmed the return to the program screen. The startup artwork stored in flash is still the original. The runtime-rendered text and return to the program provide direct evidence for the new call and continued application execution. The observed sample is 16 ticks, four above the emulator's default. The counter origin and instruction timing remain uncalibrated.

MCC completed the update. The passive capture matched all 193,952 bytes over 3,031 DFU blocks. The normal USB configuration was 215 bytes. See the [sanitized observations](../tests/fixtures/rust-splash.json). The raw USB portion leaves application entry unknown because it cannot see the LCD.

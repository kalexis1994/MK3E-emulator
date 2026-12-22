# RackForge SMALL display over USB MIDI

The 0.0.9 lab profile is a standalone 61-key display experiment. It starts at its own reset vector and presents the RF mark and AWAITING CONNECTION. It uses the existing Rust SMALL v1 terminal. The stock Arturia application, piano scanner, input drivers, lamps and program storage are inactive. The native guest exposes one USB MIDI cable on EP1 with a 101-byte configuration and the name RackForge SMALL MIDI. The shared private USB ID 1209:0001 is for isolated in-house testing only. Keep the device and build private.

## Physical result

The 61-key instrument booted this image after a 280-block transfer. All 17,888 bytes matched. Windows recognized the expected interfaces, descriptors, name and MIDI ports. The owner saw AWAITING CONNECTION and then LINK ONLINE. The dedicated Rust host received 24 sequential frame acknowledgements and a final poll for sequence 24. See [the sanitized record](../tests/fixtures/small-midi.json).

RackForge Desktop 0.1.44 subsequently ran its headless `small_arm_roundtrip` gallery against the same instrument. The device acknowledged 34 updates and a full refresh on a new session. The owner saw the screens and the return to waiting. The Desktop test matched eight reconstructed host frames and the resumed frame to its mono renderer. These are host-side snapshots. The test had no LCD readback. Navigation came from the test peer. Physical buttons, encoder and lights still need work.

## Local Desktop bundle

The private out/desktop-small-009 directory contains a debug Minimal build of Desktop, the bridge and Start SMALL.cmd. The launcher opens both processes on user request. In the current Desktop build enable SMALL output under Settings → Screen. Use a single listener on port 47861. The bridge console must stay open. Close the bridge after leaving Desktop.

For a deliberate hardware gallery test only, set KEYLAB_SMALL_PEER to the absolute rackforge-small-midi.exe path and RF_SMALL_GALLERY to 1 in the test process. Run the ignored Desktop test named above with this keyboard connected. Its peer uses an ephemeral loopback port. It stores only acknowledged host-side frames in the new temporary test directory, verifies ordered page updates and checks the second connection starts with a full refresh. Keep the ordinary emulator peer for offline testing.

## Iterating over USB

With 0.0.9 installed, layout, navigation, fonts, colors before mono conversion and plug-in state belong on the PC. Keep a full frame on both sides, send dirty pages and discard the delta base on disconnect. Updates to the PC may require rebuilding Desktop or the bridge. They do not require updating the controller.

A future firmware profile can expose capabilities, physical input events and light commands alongside Present. For live tuning, use a versioned set of named parameters with bounded ranges, stage changes in RAM, apply a validated set at a scan boundary and return the active revision. Reset to tested defaults on disconnect or reboot. Keep the profile in the PC project. Validate a final profile in the emulator before embedding defaults in a release. Changes to reset, USB descriptors and native hardware drivers still require another firmware build. No arbitrary memory access or runtime executable loading is needed.

The second soft key remained lit on entry. The owner saw the loader move its progress indication across all four soft keys. A retained output is plausible. The experiment sends no lamp commands and the source of the light remains unresolved. The device was left on 0.0.9.

## Local verification

Use a PowerShell session in the emulator checkout.

```powershell
$env:CARGO_TARGET_DIR = "$env:LOCALAPPDATA\keylab61-lab\target"
cargo test --locked --manifest-path tools/small-midi/Cargo.toml
New-Item -ItemType Directory -Force out/small-midi-check
cargo run --locked --manifest-path tools/small-midi/Cargo.toml -- preview
$env:RF_SMALL_MIDI = '1'
./build.ps1 test --locked --features private-usb-test --lib verify_small_midi_display '--' '--ignored'
Remove-Item Env:RF_SMALL_MIDI
```

The test constructs a fixed local archive in memory, verifies the header and body, boots the readback on two stack profiles, enumerates both directions and exercises the LCD over USB interrupts. It checks full and partial updates, replies, a damaged checksum, a new session and 2,000 ticks without a complete message. Optional previews come from the guest SPI trace when RF_SMALL_PREVIEWS=1. Only an explicit RF_EXPORT_SMALL_MIDI=1 runs the create-new export after those checks. This profile changes the native guest, so use the default environment for other native tests.

## Wire and host

Each [SMALL request or reply](small-link.md) becomes one SysEx consisting of F0 7D 52 46, packed bytes, one seven-bit check byte and F7. Groups of up to seven data bytes use a leading mask of high bits in low-to-high order. The packed bytes and check byte sum to zero modulo 128. This transport detects some corruption and assumes a trusted host. It provides no authentication. A complete 1,047-byte Present uses 1,203 SysEx bytes. Only one transaction can be outstanding. Capabilities advertise 128 × 64 mono, zero physical inputs or lights and a provisional ceiling of 15 Hz.

The Rust host in tools/small-midi lists ports by default. It requires one exact input/output pair. The demo sends 24 numbered frames of generated graphics, checks each acknowledgement and polls the last sequence. The bar heights are synthetic. The bridge command binds only to 127.0.0.1:47861 for Desktop's controller output. Close the emulator's competing listener first. The adapter provides four console keys and an encoder for Desktop compatibility. Enter 1–4 for taps, 5–8 for holds, p for push and < or > for turns, followed by Enter. Console RGB output describes virtual indicators. The screen returns to waiting on idle timeout.

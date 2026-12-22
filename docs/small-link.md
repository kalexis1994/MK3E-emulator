# SMALL link v1

## Boundary

The ARM guest starts with its own RF mark. Its board uses one 4 KiB virtual register page. The emulator presents panel levels, time, signed turns and complete requests to that page. The guest owns gesture timing, the event queue, protocol validation, light output and LCD commits. RackForge owns the connected menus, navigation, editing, fonts and artwork. The original Arturia application remains independent.

The lab listens on IPv4 loopback port 47861 while the Custom Rust tab is visible and in link mode. One peer can be active at a time. Local Desktop diagnostics use the same-origin WebSocket `/api/v1/small/controller?transport=emulator&source=Session`. The physical controller connection runs independently. Use a trusted local machine. The protocol assumes a trusted peer on loopback and provides no authentication. There is no physical USB transport, MIDI forwarding or firmware installation in this mode.

## Stream format

Each packet starts with six bytes. All multibyte integers are little-endian.

| Offset | Field |
| --- | --- |
| 0..1 | ASCII RF |
| 2 | Version 1 |
| 3 | Type |
| 4..5 | Payload length in bytes, excluding the header |

| Type | Direction | Payload |
| --- | --- | --- |
| 1 Hello | Host to guest | Empty |
| 2 Capabilities | Guest to host | Six u8 values for width 128, height 64, mono pages 1, RGB soft keys 4, push encoder 1, maximum refresh 30 Hz |
| 3 Present | Host to guest | u32 sequence, u8 page mask, four RGB triplets in key order, selected pages in ascending order |
| 4 Poll | Host to guest | Empty |
| 5 Acknowledge | Guest to host | Last committed u32 sequence and zero to 32 one-byte gestures |
| 255 Reject | Guest to host | Empty, end this session |

Present starts at sequence 1 with mask 0xff. Each subsequent Present increments by one. Bit n selects 128 columns covering rows 8n through 8n+7. Bit zero in each column is the upper pixel. Each lamp channel uses 0 to 63. Mask zero updates lamps alone. Unchanged images use Poll. The maximum packet is 1,047 bytes and the maximum reply is 42 bytes.

Codes 1 to 4 are taps of the four keys from left to right. Codes 5 to 8 are long presses, 9 is encoder push, 10 is one left detent and 11 is one right detent. A tap is reported on release. Holding for 650 ms emits one long gesture and suppresses the tap. Keys already down when a session starts must be released before they can trigger.

Only one transaction is in flight. The host applies events in order and sends the latest resulting image. The receiver validates the complete payload before updating the LCD. A malformed packet, sequence gap, queue overflow, disconnection or two seconds without a complete transaction clears the link. The host abandons stalled exchanges after one second. Reconnection repeats discovery and starts with a full image. Inputs are never retried across sessions.

## Repeatable verification

Run `./build.ps1 test --locked` in the lab for guest checks. Build the headless test peer with `./build.ps1 build --locked --example small_roundtrip`. Then, in a configured RackForge Desktop build shell, run the following commands.

```powershell
$env:KEYLAB_SMALL_PEER = "$env:LOCALAPPDATA\keylab61-lab\target\debug\examples\small_roundtrip.exe"
cargo test --locked -p rackforge-desktop small_arm_roundtrip -- --ignored --nocapture
```

The peer uses an ephemeral loopback port and two Rust ARM images in Unicorn. It checks replies and all LCD bytes after each transaction, including animated frames. The reference guest uses the mailbox. The [native image](native-lcd.md) uses GPIO input levels, SPI writes, SysTick and simulated bulk endpoints 0x01 and 0x81. The USB interrupt handler leaves display work to the foreground loop. For each Present, the peer checks one MIDI press and release over EP2 and compares the four RGB lamps. Disconnecting SMALL resets only interface 0. The test visits Studio, the browser, EQ, filter, compressor and spectrum. It compares eight static LCD frames with RackForge's mono output, checks disconnect recovery and verifies a full repaint after reacquisition. It prints the temporary snapshot directory. The test uses no physical device or desktop window.

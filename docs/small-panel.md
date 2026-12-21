# SMALL physical panel over USB MIDI

0.0.10 extends the 0.0.9 display profile with the four soft keys, push encoder and four RGB indicators. Only those panel controls are scanned. The piano, faders, other switches and pad input are outside this profile. The LED stream sends black to all unused positions. The host still renders each page.

## Using the bridge

Start SMALL.cmd from the private desktop-small-010 bundle, then enable **Link KeyLab** in Desktop's SMALL view. Desktop's label still refers to the emulator. Keep its console open. The USB product name remains RackForge SMALL MIDI. A display-only 0.0.9 device still supports the console fallback.

For an isolated navigation check, choose **Components** before linking. The Studio screen starts on Cutoff. Use the fourth key to browse examples, turn the encoder to move, then press the encoder to open the selection. Keys 2 and 3 move backward and forward. Holding the fourth key resets the gallery. Leave the page open to keep the connection alive.

Set `RF_SMALL_TRACE=1` before launching the bridge to log acknowledged Desktop sequence numbers and LCD page masks. The initial full frame uses mask `ff`. A zero mask changes only RGB feedback. Correlate the physical input codes in the log with subsequent frame acknowledgements and the visible screen. A frame acknowledgement alone cannot prove that the user moved a control. Leave `RF_SMALL_GALLERY` unset for this check because the automated gallery replaces hardware inputs with scripted ones.

Save edits to panel.txt next to rackforge-small-midi.exe while connected. The bridge checks it every 300 ms while processing Desktop messages. An invalid profile leaves the active mapping intact. The settings remain in the PC file. Disconnect resets the keyboard's RAM defaults and the next link reapplies the file.

| Field | Accepted values | Meaning |
| --- | --- | --- |
| hold_ms | 150–2000 | Long press threshold in nominal milliseconds |
| transitions | 1, 2, 4 | Quadrature transitions per logical turn |
| reverse | true or false | Reverse clockwise and counterclockwise |
| brightness | 0–63 | Global RGB multiplier with 63 at full output |
| keys | permutation of 1234 | Logical action assigned to each physical position, left to right |
| colors | Four space-separated auto or RRGGBB tokens | Desktop colors follow the logical action. Explicit colors override individual physical indicators. |

For example, keys=4321 reverses the four actions, holds and matching light feedback. colors=FF0000 auto auto 0020FF forces the two outer lights. The bridge sends a zero-page Present if an override changes while Desktop polls. It tracks the two sequence numbers independently.

## Device contract

[SMALL v1](small-link.md) runs inside the [USB MIDI envelope](small-midi.md). Hello returns 128, 64, 1, 4, 1, 15. A full initial Present arms gestures and suppresses held inputs. SysTick samples active-low PB14 and PC11 rows and queues debounced taps, holds, encoder pushes and turns independently of SPI writes. Acknowledge contains the device sequence and up to 26 ordered events, fitting in a single 64-byte USB MIDI transaction. The remaining events wait for another poll. Queue overflow rejects the session. Only the foreground updates SPI and the TIM3/DMA waveform.

Configuration request type 6 follows Hello. Its five payload bytes are little-endian hold duration, transition count, inversion flag and brightness. The keyboard validates the entire request, applies it in RAM and echoes the payload as type 7. A timing or direction change discards pending gestures and suppresses currently held keys. Brightness changes retain pending gestures. The two-second inactivity timeout, USB reset and link errors release the panel. There is no address, memory or executable upload command.

## Physical check on the KeyLab Essential 61 mk3

In the 0.0.10 installation USBPcap matched all 22,992 bytes of the selected member across 360 busy/idle pairs. Windows enumerated RackForge SMALL MIDI on the same port. The USB identity is shared with 0.0.9. The panel capability reply and successful settings echo distinguish this build. The transfer comparison covers the USB payload only. The application provided separate evidence by responding to the host.

The first panel-check session reported 57 LEFT and 57 RIGHT events, finishing at zero. KEY 1 through KEY 4 arrived in physical order. The owner confirmed screen changes and red, green, blue and purple feedback from left to right. These counts describe logical events. Measuring physical detents per event and verifying clockwise orientation requires an isolated turn in a known direction.

The [Desktop navigation record](../tests/fixtures/small-desktop-navigation.json) covers a live Components session on the running Desktop 0.1.44 instance. A local test client opened Desktop's KeyLab WebSocket. The first connection ended after one frame. The retry with client keepalives disabled ran for four minutes. The physical panel supplied all four tap codes and both encoder directions, with no scripted or console events. The keyboard acknowledged 6 full frames and 127 partial updates on the retry. Read-only requests to the same Desktop gallery reported Low key, Piano roll, Unsaved, Error, Steps, Envelope and Pan. The owner saw Components on the keyboard. The samples describe host state and are independent of LCD readback. The test did not change any live session parameters.

The subsequent window link acknowledged 249 frames before Desktop was rebuilt. The updated list view displays UP and DOWN with vertical chevrons. Studio's control bank retains PREV and NEXT. The separate two-frame preview used the actual 128 × 64 Studio and Components bytes from the Desktop ARM integration test. Both frames were acknowledged by the physical panel. The rebuilt Desktop was then connected live and received real dial events. The owner reported seeing the change.

### Physical encoder push and long presses

The [gesture trace](../tests/fixtures/small-panel-gestures.json) records physical inputs with the default 1234 mapping and a configured 650 ms threshold. A local client kept the Desktop Components link open. The bridge logged inputs and acknowledged frame numbers. Read-only Desktop samples supplied the selected item and key legends. Each observation groups events before the next quiet sample, including the initial frame in the first group. There is no physical press duration measurement or LCD readback.

* Encoder press (9) selected Studio from the list. A short press on key 4 (4) returned to the list. A second encoder press reopened Studio.
* Holding keys 1 through 4 in order produced 5, 6, 7, 8 once each. No extra short taps followed. Studio was already at its initial state, so these gestures required no new frames.
* Pressing the encoder on Cutoff entered edit mode with DONE, minus, plus and UNDO. A long press on key 4 (8) reset the gallery to Studio. The keyboard acknowledged both full frames. A short press on key 3 (3) then moved to Mix with a three-page update.

## Reproduction

Use RF_SMALL_MIDI=panel with the private-usb-test feature and the ignored verify_small_midi_display test described in [the display experiment](small-midi.md). It boots two ARM entry profiles and exercises the GPIO, USB packet memory, display and LED DMA paths. A separate explicit RF_EXPORT_SMALL_MIDI=1 creates the archive only after the checks. Use a fresh process or clear both variables before ordinary tests. The saved 0.0.9 archive remains the exact historical build. The display-only replay now differs in seven compiler line and column bytes and is restricted to offline tests.

The Rust host accepts ports, bridge, demo and panel-check. The last command requires panel capabilities, shows the latest gesture and the accumulated dial position, and requests red, green, blue and purple from left to right. It stops after 120 seconds or when the optional RF_PANEL_STOP_FILE appears. Keep one host connected at a time.

# An independent pad signal for application entry

The unresolved question is whether the physical loader ever transfers control to a custom application. A distinctive light sequence can give positive evidence of execution even when the display and USB never start. The current evidence covers two separate paths.

## What was seen on the keyboard

With the owner's permission, the host sent two cycles to the stock KeyLab Essential 61 mk3 in DAW Program. The owner reported the following sequence without being told the expected colors. Pad numbers are the printed numbers on the device.

| Stage | Pads reported | Hue reported | RGB values requested by host |
| --- | --- | --- | --- |
| 1 | 1 and 8 | Purple | 60, 0, 60 |
| 2 | 5 and 4 | Cyan | 0, 60, 60 |
| 3 | 2, 3, 6 and 7 | Green | 0, 60, 0 |

The [coordinated preview](../tools/identity-check/examples/pad_preview.rs) opened and closed a DAW session on the main MIDI port. It wrote eight pad colors per stage, one every 18 ms, then held for 1,550 ms. The observation confirms group positions, hues and order. It does not measure intensity, timing, individual routing within each group or the number of repetitions. Only the official firmware ran during this MIDI preview. The subsequent physical trial is documented separately.

The preview is a separate, opt-in MIDI sender. It requires an explicit flag, the owner's coordination and a session free of other DAW clients. The lab CLI and tests never invoke it.

## What runs offline

Run `./build.ps1 run --locked -- entry-signal` with the local stock package available. See `out/entry-signal.json`. This command has no device access.

1. On a fresh emulated stock board per stage, the stock routing routine and service encode a complete 36-lamp frame. The checker verifies the stock routing table, prefix and every one of the 864 GRB data bits against a reference independent of the guest's masks. All other lamps are requested off.
2. [A separate Rust ARM guest](../entry-probe/src/main.rs) begins at the application reset vector. It shares the native reset assembly and implements a separate one-shot LED transfer. It masks interrupts, establishes the stack and vector table, initializes memory, selects HSI16, checks DMA ownership and programs GPIOC, TIM3 and DMA. It never calls the stock guest. It needs no UI, LCD, host mailbox, MIDI or USB.
3. [The harness](../src/emulation/native_lcd/entry_probe/machine.rs) restricts peripheral access and decodes each transfer from guest memory. Eight runs vary the initial stack selection, interrupt mask and RAM fill. Each must show two ordered cycles of three complete frames, preserve the first RAM word, stop the timer and release the channel. All six integer hold loops run in full. The emulator checks each loop argument and resumes past a checkpoint NOP.
4. With a missing clock-ready indication or an already busy channel, the guest stops with status 1. A missing DMA completion produces status 2. All three cases reach application code with zero completed frames in the model.

The stock timer uses compare values 19 and 39. The guest uses 5 and 10 with a period of 20 ticks. The match concerns encoded bits and routing. The isolated guest appends 256 low slots after a 1,034-slot frame to end a burst independently of a later frame. This represents 320 microseconds at the assumed 16 MHz timer rate. The [candidate MCU pin table](https://www.st.com/resource/en/datasheet/stm32g0b1kb.pdf) and [timer definitions](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_ll_tim.h) support the PC6 AF1 and PWM interpretation. The exact LED part, physical waveforms and real hold times remain unmeasured. DMA completion is synthesized. The report makes no claim of electrical compatibility.

## What would settle the question

The loader is absent from the model. Neither previous trial contained this signal. The new guest is excluded from the native terminal and display builds.

For an independent physical observation, record continuously from before power-on, with the device and pads visible and host light commands excluded. Capture a stock baseline under the same conditions. A complete autonomous sequence unique to the identified diagnostic build would be evidence that the application reached the LED path. It would still leave the exact loader branch and the behavior of the two earlier images unresolved. Direct evidence of that branch would require a supported execution trace or equivalent vendor diagnostics.

Dark pads, a partial sequence or a return to MCU Flash alone cannot rule out application entry. Clock setup, channel ownership, a reset during startup or a physical signaling mismatch can all hide the signal. Keep the [USB and LCD observations](boot-diagnostics.md) separate.

## Owner-coordinated experiment 0.0.3

The owner requested a physical trial after the stock MIDI preview. [The offline packaging tool](../tools/entry_signal_trial.py) checks the local ELF, flat image, emulator report and recovery archive against pinned hashes. It uses the previous single-member container convention for product 652. The undocumented header pair remains 00 01. Its meaning, loader acceptance, erase scope and protection of the preceding region remain unknown. This is an experimental local artifact with no supported custom installation path. It can leave the keyboard unusable.

| Private artifact | Bytes | SHA-256 |
| --- | ---: | --- |
| RackForge-61-PADS-0.0.3.kle3 | 4,925 | `50ff73baad4644a58209d75b45763e3957039b6ed7a279a4a1e06cde9391c5cf` |
| Application ending at 0x080088CC exclusive | 4,300 | `c58290ea13b32ea69feccc71d25ac9b1fc4b516b44e6d307d8cd14708a676867` |
| Official recovery 1.2.1 | 581,399 | `c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93` |

The local directory `out/entry-signal-003` preserves the artifacts separately from the earlier trials. The application intentionally has no USB interface, LCD output or musical functions. It stops after the second green stage. The final pads may retain their last color. A host timeout is possible even with successful entry. Restoring normal operation requires the official firmware if this image is installed. [Arturia documents official recovery](https://support.arturia.com/hc/en-us/articles/4405748009362-MIDI-Control-Center-MCC-Firmware-Update) with contextual buttons 3 and 4 at power-up. That depends on a working loader.

## Physical result

**0.0.3 failed to demonstrate entry. Do not reinstall it.** The owner selected the experimental package in MCC and reported remaining in update mode. The screenshot showed “Failed to open the device” and a suggestion to check for another application. No pad illumination was observed. There was no independent measurement of the LED line. The error alone cannot establish device contention.

| Time since monitoring began | Same-port observation |
| ---: | --- |
| 0.000 s | Normal configuration verified, 215 bytes |
| 19.438 s | MCU Flash verified, 27 bytes |
| 34.735 s | First unavailable sample in the next gap |
| 35.125 s | MCU Flash verified again, 27 bytes |
| 119.188 s | Normal configuration verified after official recovery, 215 bytes |

The owner confirmed that official 1.2.1 restored operation. Windows reported MIDI, DINTHRU, MCU/HUI and ALV in good standing. The monitor stopped at 144.719 seconds after 6,590 samples. The largest sampling gap was 79 ms. The [portable record](../tests/fixtures/entry-signal-trial.json) includes the transitions, checksums and observations without device identifiers. The local raw log is `out/boot-20261221T001830476243Z/events.jsonl`.

The two MCU Flash verifications bracket an interval of unavailable samples. They cannot time a reset or establish what code ran between them. Unlike the two display trials, this recording contains no DFU status replies. It cannot show whether the image reached flash. The stable update mode is inconsistent with the intended sustained idle state of a successfully running guest unless a reset, external intervention or other unexpected behavior occurred.

The next useful evidence would be a supported device-side boot reason or program-counter trace spanning the loader decision and application reset, or a vendor diagnostic identifying the last successful update stage. A repeat of the same transfer or another host error screenshot would leave these questions open.

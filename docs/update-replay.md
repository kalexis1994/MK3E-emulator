# KeyLab Update replay

Run from the emulator repository. Both modes write a JSON report and print a summary. Neither opens the installed package, accesses USB, writes firmware or executes a bootloader image.

```powershell
./build.ps1 run --locked -- replay-update --output out/update-portable
./build.ps1 run --locked -- replay-update --captures out --output out/update-check
./build.ps1 test --locked --lib update_replay
```

The portable command uses versioned evidence in [tests/fixtures](../tests/fixtures). The second command also indexes local `status-*/events.jsonl` files by SHA-256. All 18 referenced logs must match. Missing or changed files, different reply order or bytes, and inconsistent application-mode observations fail the run. Only use the report from a successful run. The report omits paths, serials, firmware contents and trace data.

## What the model computes

* [STM32G0 USB](../src/emulation/update_replay/stm32g0_usb.rs) models D+ attachment, enumeration, the EP0 stall lifecycle and a relative clock. It shares the pull-up bit definition with the application emulator. USB hub events cannot identify the processor instructions that caused them.
* [USB DFU](../src/emulation/update_replay/usb_dfu.rs) advances through idle, download synchronization, busy, download idle and manifestation. The captured host schedule polls twice per block. Error persists across subsequent SETUP packets even though EP0 recovers. The model stops at the last supported state.
* [Arturia Update](../src/emulation/update_replay/arturia_update.rs) supplies device and configuration descriptors, public strings, the observed first-upload stall and a separate application-mode request. The [replay driver](../src/emulation/update_replay/transfer_model.rs) converts recorded intervals into port events. Windows may complete the pending request slightly after the hub reports disconnection.

## Validation coverage

| Evidence | Inputs | Checks |
| --- | --- | --- |
| [Manual enumeration](boot-enumeration.md) | Passive Update and normal power cycles | First three control outcomes, including the qualifier STALL and the following successful language read |
| [Profile](../tests/fixtures/physical-update-usb.json) and [labels](../tests/fixtures/usb-string-labels.json) | Public descriptor selections | Device and configuration bytes, five labels and 16 requested response lengths |
| [Early idle](../tests/fixtures/dfu-early-status.json) and [first upload](../tests/fixtures/dfu-upload-probe.json) | Read order and one observed idle upload scenario | 15 idle replies and seven probe events including STALL and persistent error |
| [Nine historical transfers](../tests/fixtures/dfu-transfer-endings.json) | Application size plus the 64-byte member prefix | Derive the block count by rounding up to 64 bytes, check final three replies per capture and 30,569 modeled status replies in total |
| [Official run](../tests/fixtures/official-update-timeline.json) and [logo pair](../tests/fixtures/logo-trial.json) | MCC byte counts, control and port timestamps, observed profiles | 3,023 busy/idle pairs each, terminal response, completion timing and port ordering |
| [RF08 repeat](../tests/fixtures/entry-delay-activity.json) and [RF05 repeat](../tests/fixtures/usb-entry-repeat.json) | Two diagnostic and recovery pairs | Response counts and terminal state for both pairs, plus identified mode requests for RF05 |

The full local run compares 61,014 download status replies, 16 initial state replies and 22 idle/probe events. Five application-mode requests are checked separately against the recorded control frames through reconnect. Portable mode compares summaries where complete logs are unavailable and reports `raw_events_compared` as null.

The [validation comparison](validation-evidence.md) links ten equal-length runs and checks the logo application through virtual MIDI identity.

## Interpretation

Read the [boot path comparison](boot-paths.md) for the alternative histories simulated from the same detached controller state. The corresponding ARM countdown replay runs with `boot-timeline`.

The [reference study](stm32g0-dfu-comparison.md) explains the differences from ST examples. The mode-switch timeline starts at the final GETSTATUS completion. Times and reconnect profiles are measured inputs. Neither the logo trial nor its recovery provides an independent instruction trace. Both have the same modeled DFU ending. The report leaves processor reset, image rejection and application entry unknown. The [Unicorn boot timeline](boot-timeline.md) starts separately at application reset.

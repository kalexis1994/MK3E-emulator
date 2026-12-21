# KeyLab Update replay

Run from the emulator repository. All modes write a JSON report and print a summary. They work offline without accessing USB, writing firmware or executing a bootloader image.

```powershell
./build.ps1 run --locked -- replay-update --output out/update-portable
./build.ps1 run --locked -- replay-update --captures out --output out/update-check
./build.ps1 run --locked -- replay-update --captures out --archives out --output out/openlab-study
./build.ps1 test --locked --lib update_replay
```

The portable command uses versioned evidence in [tests/fixtures](../tests/fixtures). The second command also indexes local `status-*/events.jsonl` files by SHA-256. All 18 referenced logs must match. Missing or changed files, different reply order or bytes, and inconsistent application-mode observations fail the run. Only use the report from a successful run. The report omits paths, serials, firmware contents and trace data.

## OpenLab validation hypothesis

The [OpenLab verifier](https://github.com/akumanara/openlab-minilab3/blob/main/tools/mnl3.py) is a host-side file checker. Its [protocol notes](https://github.com/akumanara/openlab-minilab3/blob/main/docs/update-protocol.md) leave the internal loader checks unresolved. The [Rust checker](../src/emulation/update_replay/openlab/member.rs) independently evaluates the two additive checks, vendor, declared length, format, inclusive address limit, reserved area, initial stack and Thumb reset address. It requires both vectors to be present, and widens address arithmetic to avoid overflow. Product selection is separate. Product 652 identifies the KeyLab 61 member. The model uses the member's own base and declared limit, without substituting MiniLab addresses or treating those fields as evidence of physical erase safety.

Portable replay uses [recorded member facts](../tests/fixtures/arturia-member-checks.json). With `--archives out` the [archive reader](../src/emulation/update_replay/openlab/archives.rs) checks the SHA-256 of each local KeyLab package before parsing its members. It recomputes the facts and requires equality with the Python observations. The MiniLab controls always use the portable facts. Both paths produced identical per-attempt reports with the current local files.

The [history mapping](../src/emulation/update_replay/openlab/history.rs) identifies each reference by trial label before comparing the predicted and measured result. For each available case the USB model processes the member length through manifestation. It then branches from a copy of the USB state without changing recorded times, state 7, or the observed profile. This is a hypothetical decision point. Neither its location nor the loader code has been observed.

The question scored is whether the device returns to Update. A failed check selects the loader. Passing the checks permits handoff. Stock and logo use the normal application branch. The diagnostic branch makes no promise of a normal MIDI device. The baseline excludes an application returning to the loader. A second run omits the application checksum from the decision. A separate early-return branch tests whether the same USB outcome is possible after executing code.

| Observations | Attempts | Full model agrees | Agreement without application sum |
| --- | ---: | ---: | ---: |
| RF03, RF04, RF05 twice, RF07, RF08 twice, logo | 8 | 8 | 0 |
| RF01 and RF02 | 2 | Unknown | Unknown |
| Official 1.2.1 controls and restorations | 12 | 12 | 12 |

All eight evaluable returns to Update fail only the application sum. They represent six distinct archives. The twelve normal observations use one archive. The alternate early-return branch also yields Update for all eight failures. The result identifies a single file property consistent with every evaluable run. It cannot establish that the physical loader applies that rule or that rejection preceded the first instruction. None of these historical traces verified outbound contents.

The 22 rows in `openlab_hypothesis.runs` include the 16 original transfer replays, four display trial summaries from the other PC and two RF03 port observations. RF03 has no captured DFU replies. Its modeled download uses the recorded file length. The 61,052 raw events apply only to the original 18 logs, including two read-only sessions. RF06 had no observed physical transfer.

RF01 and RF02 retain their observations and null predictions. Trial reconstructions using Rust 1.97.1, 1.98.0, 1.98.1 and 1.99.0 did not match the [historical payload digests](../tests/fixtures/display-trials.json), even where the size matched. If the original files become available in `bank-display` and `bank-display-candidate` below the archive root, the reader requires the exact recorded package digest before evaluating them. A similarly named replacement cannot supply this evidence.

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

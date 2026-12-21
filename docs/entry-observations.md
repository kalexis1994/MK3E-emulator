# Can the host distinguish an immediate restart from staying in Update?

The two histories in the [boot path model](boot-paths.md) remain compatible with the USB captures. This experiment checks two potential sources of additional evidence. It does not execute the loader, simulate the physical reset or change the keyboard.

```powershell
./build.ps1 run --locked -- entry-observations --output out/boot-evidence
./build.ps1 test --locked --test entry_observations
```

## Did the first instruction produce an external event?

The [single-step experiment](../src/emulation/early_entry/first_instruction.rs) starts a fresh virtual processor with flash and SRAM for each case. It runs one Thumb instruction with each incoming interrupt mask. It checks the instruction hook and the next PC against the independent Capstone decode, records register changes and checks all guest data accesses. The PC alone at the reset address would only establish arrival.

All five diagnostic payload digests matched the archived builds on this machine. Check `matches_trial_payload` on other builds. The digest comparison cannot establish what was present in physical flash.

| Application | First instruction | Observed effect |
| --- | --- | --- |
| RF03, RF04, RF08 | `cpsid i` | PRIMASK becomes 1 or remains 1 |
| RF05 | `mrs r0, primask` | R0 receives the incoming mask |
| RF07 | `movs r6, #7` | R6 changes from the test sentinel to 7 |
| Official 1.2.1 build 746 | `ldr r0, [pc, #0x34]` | R0 receives one word from application flash |

There were no data writes or peripheral accesses in any of these steps. The stock read is a positive control for the data observer. No tested instruction directly requested a reset. The experiment cannot rule out an independent watchdog, external reset, failed fetch, exception or different initial state on the device. In particular an unchanged PRIMASK after a masked entry is compatible with successful instruction completion.

## Does the normal application expose a reset cause?

The [second experiment](../src/emulation/entry_observations/reset_flags.rs) uses the [ST STM32G0B1 CMSIS definitions](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g0b1xx.h) for the candidate chip. It seeds RCC_CSR with zero and then each of the seven reset-source bits individually on fresh processors. These values isolate software dependencies. Real hardware can set several flags together.

Build 746 runs from its reset vector to scheduler entry, then handles the virtual host's enumeration callbacks. All eight runs showed 15 reads and eight writes at RCC_CR as a control. The application made zero accesses to RCC_CSR and no writes to the modeled watchdog register ranges. The 58 startup LCD transfers, device and configuration descriptors, and MIDI port names were identical. The USB device and configuration bytes matched the [normal capture](../tests/fixtures/physical-usb.json).

This checks the stock application only. No reset flags were recovered from the real keyboard. The Update implementation could inspect or clear flags before the application starts. Restoring the official firmware introduces another boot and cannot be assumed to preserve an earlier cause. A reset source alone would still lack the instruction address.

## Evidence that would resolve the ambiguity

* An explicit boot decision tied to the attempted image could establish rejection before handoff. A completed MCC request only describes the host transaction.
* A continuous execution trace showing the application instruction, its successor and a subsequent reset would establish execution followed by reset. A later application-specific USB marker could establish entry without locating a reset.
* The current PC and USB recordings contain neither observation. Repeating the same flash with the same observers would leave the immediate-restart case open.

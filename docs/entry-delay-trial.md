# RF 08 · delaying the earliest application work

**Experimental. No general-purpose firmware, MIDI, LCD or USB endpoints.** The [RF 07 experiment](port-pulse-trial.md) returned to MCU Flash. Its transfer and port observers had independent origins. RF 08 pairs them with a common time origin and places a delay before stack, SRAM or peripheral use. It never requests a reset.

## Discriminating observation

The Thumb reset vector selects 0x080078C1. The linked [reset prefix](../early-entry-probe/src/reset.s) disables maskable interrupts, marks R6, sets R4 to 2^26, then executes SUBS and BNE 67,108,864 times. The two-instruction loop requires 134,217,728 instructions. Assuming a single-issue core at or below the [STM32G0B1 maximum of 64 MHz](https://www.st.com/resource/en/datasheet/stm32g0b1re.pdf#page=12), even one cycle per instruction requires at least 2.097152 seconds. The inherited clock and actual device core are unmeasured.

After the countdown, the guest records RF08 and DONE in SRAM and follows the RF 07 pulse path. The saved PRIMASK reflects the guest's mask. The five-pulse timestamps in the simulation start at the modeled SysTick epoch **after** the loop. A full run ends detached. The guest has no flash driver. The installation itself writes flash.

* An Update profile well before the minimum interval from the state 7 reply is inconsistent with completing the countdown before returning, assuming entry follows that reply and both observations belong to the same boot. For a conservative check the reader starts even earlier, at the initial GETSTATE request. A rejection and a reset during the countdown can look identical.
* A recognizable delayed pulse sequence followed by MCU Flash supports entry and subsequent return. Timing alone cannot identify the reset source.
* A long delay or no new device without a pulse sequence is inconclusive. An inherited watchdog, unexpected exception, unverified clock or filtered event could change the result.

## Offline checks

Run `.\build.ps1 run --locked -- entry-delay` and `.\build.ps1 test --locked --test early_entry --test port_pulse`. [Unicorn](../src/emulation/port_pulse/entry_delay.rs) checks the 12 reset bytes, the initial and final counts and both PC checkpoints with only flash mapped. All eight initial states run the full loop. SRAM is mapped after the delay and peripherals after the entry record. Three injected failures exercise the existing signal path. The loader is absent from the model.

The 840-byte image has SHA-256 `fca8a1f51cb0c8fab8c36cd9b11c37425bf5d0355210861c046deecf320cfe19`. The private 1,468-byte archive has SHA-256 `d3c6fd6f1d208b41eabf1b57156a9620ddb73fcc3641fb8088f847e1b20ce6d3`. The verified stock 1.2.1 package was preserved separately. The 64-byte prefix plus application calls for 15 busy/idle pairs, one more than RF 07. A matching count alone cannot verify payload bytes.

Run `python -m unittest tools.test_entry_delay tools.test_dfu_tail` for synthetic controls. The [offline reader](../tools/entry_delay_report.py) checks the paired hashes, clock watchdog, complete status sequence and port changes. It uses a 50 ms margin for early-return classification and leaves the loader decision and reset cause unknown.

## Physical result

**The paired trace rules out a completed countdown before the observed Update return under the stated assumptions. Entry itself remains unresolved.** The owner selected RF 08 once in MCC, observed an error and saw the keyboard stay in Update. The official 1.2.1 recovery restored the program. Independent hub reads confirmed the 27-byte Update and 215-byte normal configurations. All capture processes exited. Do not repeat the same installation.

| Observation | RF 08 | Stock restoration |
| --- | ---: | ---: |
| Initial GETSTATE | 02 | 02 |
| DFU replies | 32 | 6048 |
| Busy/idle pairs | 15 | 3023 |
| First GETSTATUS | 46.983 ms | 2114.980 ms |
| Final GETSTATUS | 00 01 00 00 07 00 | 00 01 00 00 07 00 |
| State 7 to disconnect | 516.381 ms | 515.845 ms |
| Disconnect to reconnect | 104.497 ms | 125.242 ms |
| Reconnect to profile | 314.733 ms | 320.091 ms |
| State 7 to profile | 935.611 ms | 961.178 ms |
| Profile | Update | Normal |

The clocks were paired separately in each session. Maximum sampled system versus performance counter deviation was 8 µs and 296 µs respectively. Both ETW streams ended without reported losses. There was one disconnect and one reconnect per recording. No five-pulse candidate appeared. The RF 08 disconnect duration was within 3 µs of RF 07. That single comparison has no statistical error bound.

From the start of the initial GETSTATE request to the Update profile, only 1123.636 ms elapsed. This includes the transfer itself and still falls 973.516 ms short of the conditional loop minimum. The new image could not have completed the countdown and then failed during its later RAM or USB setup before that return. The evidence still permits rejection, an earlier reset, an exception before completing the loop, or a difference between the selected package and what the processor fetched. No observations establish the contents of flash.

Replay with `python tools/entry_delay_evidence.py` on the original PC or see the [portable record](../tests/fixtures/entry-delay-trial.json). The recovery GETSTATE reply was captured at the beginning of the next MCC operation. It cannot identify the previous boot decision.

# RF 06 · first instruction and SRAM evidence

The [RF 05 trial](usb-entry-trial.md) left one question open. Did the processor ever execute an application instruction? RF 06 defines exactly which observations would answer that question. Unicorn starts at the application reset vector by construction. The physical boot decision remains unknown.

## Reproduce offline

```powershell
.\build.ps1 run --locked -- early-entry
.\build.ps1 test --locked --lib early_entry
.\build.ps1 test --locked --test early_entry
```

The command uses the stock 1.2.1 application for vector layout checks. It writes `out/early-entry.json` with the current build digest, linker symbols, eight CPU snapshots, the first run's ordered PCs and data accesses, stale-record controls and three earlier builds. It opens no device and produces no update package.

## Observation points

For the measured 272-byte image with SHA-256 `f17c10546723463a063a3ad0d12a9f90795ceac8c0d8910d03f6154ca1bcb8ee`, the Thumb reset vector is `0x080078c1`. Use the report for each rebuild. PCs below are instruction addresses.

| PC | Evidence from a continuous trace of this image |
| --- | --- |
| `0x080078c0` | Reset entry reached. A fetch alone leaves instruction completion open. |
| `0x080078c2` | The first instruction completed if the trace shows the preceding reset instruction setting R6 to 6. No data access yet. |
| `0x080078d6` | The old completion word was cleared and the RF06 header written. |
| `0x08007900` | The complete sequence of nine stores and final barrier ran. This is the terminal loop. |
| `0x08007902` | Separate exception loop if the application vectors are active. RF 06 never selects a vector table. |

[Reset](../early-entry-probe/src/reset.s) samples PRIMASK before masking interrupts. It reads the core registers directly without a stack frame, runtime initialization, clock setup, system page, device registers or a call to the loader. The loader's prior hardware configuration is unknown. The experiment assumes privileged Thread mode and does not simulate asynchronous exceptions, resets or watchdogs.

The linker reserves 32 bytes from `0x20000004` through `0x20000023`. The first RAM word is untouched. The eight little-endian words in order are RF06, incoming PRIMASK, CONTROL, IPSR, MSP, PSP, active SP and DONE. The first store clears DONE at `0x20000020`. The final store publishes it again. A snapshot alone cannot establish freshness. An old record can be byte-for-byte identical before entry, after the first instruction and after completion.

## Controls

The [machine](../src/emulation/early_entry/machine.rs) maps only the application flash pages and SRAM. The eight runs combine two dirty SRAM fills, two stack selections and both interrupt mask states. Verification checks all of RAM, the complete store sequence and the data read bounds. The tests interrupt the program before each of its 24 instructions with a valid old record, reject reordered writes and exercise both terminal loops.

The same memory map stops the earlier probes at the first access to the missing system page. The counts below exclude the blocked instruction.

| Probe | Completed instructions | Blocked PC | Destination |
| --- | ---: | --- | --- |
| RF 03 | 8 | `0x08007bda` | VTOR at `0xe000ed08` |
| RF 04 | 8 | `0x0800794a` | VTOR at `0xe000ed08` |
| RF 05 | 25 | `0x080078dc` | SysTick control at `0xe000e010` |
| RF 06 | 24 | None | Only the reserved SRAM record |

All three earlier rebuilds matched the trial payload digests on the development PC. Check `matches_trial_payload` before attributing these offsets to an archived build. The deliberately unmapped addresses test the observer. They reveal no physical fault location.

## Physical evidence still needed

A manufacturer-supported execution trace covering reset and the next instruction could establish entry. A supported boot decision log could separately establish whether the loader selected the application. Preserve the exact image identity and trace origin. A raw SRAM dump, a single PC sample, DFU success or a missing USB device cannot establish the full sequence.

The current hub monitor and USBPcap have no access to core registers or SRAM. RF 06 has no USB transmitter, pad or LCD signal. A silent installation would produce no discriminating evidence with the available equipment. The keyboard remains on the recovered official firmware. The report keeps physical execution unknown and flash readiness false.

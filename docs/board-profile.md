# Board identification and application entry

Run `./build.ps1 run --locked -- board-profile` with the installed 61-key build 746. The command writes `out/board-profile.json`. The [profile code](../src/emulation/board_profile.rs) runs the original application in Unicorn and independently verifies a small ARM reset fixture. Both experiments are offline.

## Evidence from the original application

The application reaches the scheduler with synthetic ready bits. The report records the first instruction accessing each selected register and counts reads and writes. Names below assume the [ST STM32G0B1 register map](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g0b1xx.h).

| Observation | Interpretation |
| --- | --- |
| Initial MSP 0x20024000 and application base 0x08007800 | Consistent with 144 KiB SRAM from 0x20000000 and a relocated application. |
| Two writes to 0x40000000 during initialization, first access at 0x080134D8 | TIM2 control. This address conflicts with the virtual guest mailbox. |
| IRQ15 vector 0x0800841D | A separate call through this vector reads 0x4000000C, 0x40000010 and 0x40000024, matching TIM2 interrupt enable, status and counter. |
| IRQ8 and IRQ9 point to 0x080083B1 and 0x080083C1 | Consistent with USB and DMA1 channel 1. |
| IRQ30 uses the common default handler. The following word is zero. | Consistent with a table ending at IRQ30 and one padding word. The zero alone cannot prove the absence of IRQ31. |
| Nine writes to 0x50000C0C | Final GPIOD pull-ups on PD0 through PD6, PD8 and PD9 agree with the key and button input models. |

For the IRQ15 test the lab clears the emulated timer enable bits in DIER and pending events in SR, resets the register trace and invokes the vector as a subroutine. This isolates the reads from initialization. It does not simulate exception entry, priorities or real interrupt delivery.

## Working part selection

Of the three ST templates compared, [STM32G0B1](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Source/Templates/gcc/startup_stm32g0b1xx.s) fits best. [STM32G0B0](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Source/Templates/gcc/startup_stm32g0b0xx.s) reserves IRQ15. [STM32G0C1](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Source/Templates/gcc/startup_stm32g0c1xx.s) also supports TIM2 and adds an IRQ31 handler. A vendor could omit an unused entry, so G0C1 remains possible. These comparisons do not uniquely identify silicon.

The [STM32G0B1 datasheet, DS13560 Rev 6](https://www.st.com/resource/en/datasheet/stm32g0b1kb.pdf) gives the memory options and pinouts in figures 8–12. Assuming PD8 and PD9 are connected, the LQFP64 layout exposing both pins fits, as do larger packages. The LQFP64 variant using those positions for VSS and VDDIO2 does not fit that wiring. An application ending at 0x08036B44 needs more than 128 KiB from the conventional flash base. Both 256 and 512 KiB remain possible. Neither the update slot limit nor emulator mappings measure physical capacity.

## Reset experiment

The [linker script](../startup-probe/memory.ld) reserves the first RAM word, starts at the observed application base and limits flash to 128 KiB for the experiment. The build uses the Rust toolchain's LLVM objcopy to keep the initial values for RAM at their ELF flash load address. Files stay in Cargo's build directory.

The [entry code](../startup-probe/src/reset.s) assumes privileged thread mode. It masks configurable interrupts, reloads MSP, selects the main stack, writes VTOR, copies initialized data and clears BSS. All populated exception and external interrupt slots lead to a parked handler. The reset vector has its own entry.

The [test harness](../src/emulation/startup_probe.rs) checks the 48-word window against the original, then runs four combinations of initial MSP or PSP selection and SRAM filled with 0xA5 or 0x5A. It supplies a stale stack pointer in both modes. At the first Rust instruction it checks the active stack, interrupt mask, system page, eight initialized bytes, 32 cleared bytes and every other SRAM byte. A corrupted initializer must fail. No peripheral addresses or virtual host services are mapped. The Cortex-M0 model treats VTOR as a memory location. This tests the store, leaving actual vector dispatch unverified.

Run `./build.ps1 test --locked --lib startup_probe` without an Arturia package or `./build.ps1 test --locked --test board_profile` for the comparison with build 746.

## Outstanding hardware evidence

Confirm the chip marking and board revision from an existing board photo or service record. Establish the loader's entry state, interrupt routing, clock sources and flash geometry before choosing drivers. The probe stops before any LCD, USB or panel code. The SMALL guest still runs on the virtual board. The [update study](update-package.md) tracks package acceptance, settings preservation and recovery separately. No custom update is produced.

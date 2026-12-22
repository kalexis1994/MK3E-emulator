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

## Application entry and USB selection

The [hardware experiments](../src/emulation/board_profile/hardware.rs) start at the original application reset vector 0x08008DC1. The package starts at 0x08007800. It supplies no preceding loader code. The three runs below are controlled experiments with synthetic initial state.

| Initial stack | PRIMASK | USBSEL at entry | USBSEL at scheduler |
| --- | --- | --- | --- |
| MSP | 0 | 0 | 0 |
| PSP | 1 | 1 | 1 |
| MSP | 1 | 2 | 2 |

Before constructors the active SP is 0x20024000 and VTOR is 0x08007800. CONTROL, PRIMASK and the sentinel at the first SRAM word survive to this checkpoint. No write to 0x40021058 was observed through scheduler entry. The [ST clock definitions](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_hal_rcc_ex.h) map USBSEL 0, 1 and 2 to HSI48, HSE and PLLQ respectively. The loader's actual clock selection remains unknown.

At the default scheduler checkpoint the application requests HSI48, enables the USB gate and D+ pull-up and leaves the CRS gate off. PLLCFGR reads 0x32021003 and SysTick reload is 63,999. A 1 ms core tick would imply 64 MHz. Ready flags are synthetic. These observations cannot establish oscillator frequency, synchronization or USB reliability on a board.

## Key matrix

The original routine selects the next row after sampling. The lab invokes it 16 times and indexes the observed GPIOC BSRR writes by selected row, including the wrap to zero. Each write matches the table at 0x0802FCE8. PC0–PC3 and PC5 have a combined mask of 0x2F. The high bits in row order are decimal values `2 34 10 42 6 38 0 32 8 40 4 36 12 44 14 46`. PC5 alternates within each pair. The key contacts use active-low PD0–PD6 and PD8. PD9 also has a pull-up. It falls outside the key masks.

TIM14 has prescaler 63 and reload 19. The experiment does not measure physical row delay or contact bounce. The native guest selects and reads each row within one simulated SysTick scan.

## LED data path

The lab assigns a distinct RGB triplet to each of 36 IDs through the original routing routine. It sets the emulated task state byte to idle to stand in for an earlier DMA completion, runs the original service at 0x0800E250 and advances the scheduler 40 ticks. The resulting DMA1 channel 4 transfer points from 0x20007508 to TIM3 CCR1 at 0x40000434. The [ST DMAMUX definitions](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_ll_dmamux.h) identify request 32. The PC6 AF1 selection agrees with TIM3 channel 1 on the candidate chip.

The transfer has 1,034 halfwords. The first is 19, followed by 169 zeros. The remaining 864 values encode 36 colors in GRB order with the most significant bit first. The test checks every compare value against its expected bit, including the ID order in `hardware.leds.id_by_slot`. TIM3 has prescaler 0 and reload 79. At an assumed 64 MHz, the period is 1.25 µs with compare values 19 and 39. These are buffer contents. Physical edges, polarity, latch timing, wiring and the LED part number need independent confirmation.

## Storage geometry from the original application

The [storage experiment](../src/emulation/board_profile/flash.rs) installs virtual storage, runs the original program preparation and save routines for six synthetic programs and records the guest's writes to the flash control register and data addresses. The address trace is independent of the virtual erase hook's page-size calculation. The hook still supplies erase completion and the initial factory words.

| Program slots | Observed page field | First store | Bytes written per save |
| --- | --- | --- | --- |
| 1 and 2 | 123 | 0x0803D800 | 2,048 |
| 3 and 4 | 122 | 0x0803D000 | 2,048 |
| 5 and 6 | 121 | 0x0803C800 | 2,048 |

Each save produced one erase request with the bank bit clear and 512 consecutive 32-bit stores. Bytes outside the selected 1,024-byte slot remained unchanged. The original conversion routine at 0x0800E874 maps page 15 to 0x08007800 and page 16 to 0x08008000. The difference agrees with the 2 KiB pages in [ST RM0444, chapter 3](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf#page=70).

The second experiment invokes only the original address conversion routine at 0x0800E880 with synthetic capacity, sales type and option values. The combinations follow the [ST HAL bank definitions](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_hal_flash.h#L814-L830). Values below are the raw return values of the function.

| Synthetic capacity | Assumed organization | Application start | Last stock byte | User storage start | Settings at 0x0803E800 |
| --- | --- | --- | --- | --- | --- |
| 256 KiB | One bank | 15 | 109 | 121 | 125 |
| 256 KiB | Two banks | 15 | 301 | 313 | 317 |
| 512 KiB | Two banks | 15 | 109 | 121 | 125 |

The second row uses a 256 offset in the function result for the upper bank. For example, 301 corresponds to local index 45. These values are software encodings. The experiment never writes a physical option byte and never performs an erase under the alternative profiles. The physical capacity, bank mapping, loader erase policy and any reserved regions remain unknown. The original application and the loader are separate programs.

## Working part selection

Of the three ST templates compared, [STM32G0B1](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Source/Templates/gcc/startup_stm32g0b1xx.s) fits best. [STM32G0B0](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Source/Templates/gcc/startup_stm32g0b0xx.s) reserves IRQ15. [STM32G0C1](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Source/Templates/gcc/startup_stm32g0c1xx.s) also supports TIM2 and adds an IRQ31 handler. A vendor could omit an unused entry, so G0C1 remains possible. These comparisons do not uniquely identify silicon.

The [STM32G0B1 datasheet, DS13560 Rev 6](https://www.st.com/resource/en/datasheet/stm32g0b1kb.pdf) gives the memory options and pinouts in figures 8–12. Assuming PD8 and PD9 are connected, the LQFP64 layout exposing both pins fits, as do larger packages. The LQFP64 variant using those positions for VSS and VDDIO2 does not fit that wiring. An application ending at 0x08036B44 needs more than 128 KiB from the conventional flash base. Both 256 and 512 KiB remain possible. Neither the update slot limit nor emulator mappings measure physical capacity.

## Reset experiment

The [linker script](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/startup-probe/memory.ld) reserves the first RAM word, starts at the observed application base and limits flash to 128 KiB for the experiment. The build uses the Rust toolchain's LLVM objcopy to keep the initial values for RAM at their ELF flash load address. Files stay in Cargo's build directory.

The [entry code](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/startup-probe/src/reset.s) assumes privileged thread mode. It masks configurable interrupts, reloads MSP, selects the main stack, writes VTOR, copies initialized data and clears BSS. All populated exception and external interrupt slots lead to a parked handler. The reset vector has its own entry.

The [test harness](../src/emulation/startup_probe.rs) checks the 48-word window against the original, then runs four combinations of initial MSP or PSP selection and SRAM filled with 0xA5 or 0x5A. It supplies a stale stack pointer in both modes. At the first Rust instruction it checks the active stack, interrupt mask, system page, eight initialized bytes, 32 cleared bytes and every other SRAM byte. A corrupted initializer must fail. No peripheral addresses or virtual host services are mapped. The Cortex-M0 model treats VTOR as a memory location. This tests the store, leaving actual vector dispatch unverified.

Run `./build.ps1 test --locked --lib startup_probe` without an Arturia package or `./build.ps1 test --locked --test board_profile` for the comparison with build 746.

## Outstanding hardware evidence

Confirm the chip marking and board revision from an existing board photo or service record. Establish the loader's entry state, interrupt routing, clock sources and flash geometry before choosing drivers. The probe stops before any LCD, USB or panel code. The SMALL guest still runs on the virtual board. The [update study](update-package.md) tracks package acceptance, settings preservation and recovery separately. No custom update is produced.

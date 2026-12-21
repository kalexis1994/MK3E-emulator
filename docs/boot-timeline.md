# Application reset through USB attachment

Run `cargo run --offline --locked -- --output out/attachment-study boot-timeline` with the local official 1.2.1 build 746 package. Run `cargo test --offline --locked --test boot_timeline` for regression checks. Both stay offline. The [report generator](../src/emulation/boot_timeline/mod.rs) starts at the application vector. The loader and the physical USB bus are absent. In this report `attached` means that the guest requested the D+ pull-up.

## Official replay

The observer counts instruction entries in application flash. Code landmarks count preceding entries. Register writes include the store. The reset loops copy 1,434 words and clear 12,006, matching the two independently checked SRAM regions.

| Landmark | Count | Evidence |
| --- | ---: | --- |
| Constructors | 56,650 | PC 0802EA74 |
| Main | 150,133 | PC 080081D4 |
| First clock selection write | 150,519 | CFGR 00000000 |
| PLL selected | 151,820 | Synthetic readback 00007012 in R2 |
| New SysTick reload | 152,389 | 63,999 |
| First IRQ enable | 152,762 | NVIC bit 9 |
| Two display delays | 172,711–173,027 | Six handler entries per wait, ten instructions between waits |
| First and last SPI data stores | 173,152–261,678 | 2,107 bytes |
| USB peripheral clock enabled | 320,493 | APB enable bit 13 |
| USB IRQ enabled | 320,536 | NVIC bit 8 |
| USB pull-up | 321,158 | PC 08014814 |

The [detailed LCD trace](native-lcd.md#original-build-746-evidence) executes all 58 SPI groups before attachment. The CPU model records PRIMASK transitions and interrupt enables. It injects the original SysTick routine as a subroutine during waits and restores the interrupted register context. Other interrupt delivery, hardware exception overhead, flash stalls, oscillator settling and real SPI polling cadence are uncalibrated.

## Controlled failures

Only the readiness signal changes in the [clock experiment](../src/emulation/boot_timeline/clock_fault.rs). The original poll at 08012370 repeats for elapsed ticks 0, 1 and 2. At tick 3 the routine returns status 3. The caller at 08007F28 then tries the alternate configuration. The first PLL selection uses HSE and the second uses HSI, following the [STM32G0B1 register fields](https://raw.githubusercontent.com/STMicroelectronics/cmsis-device-g0/master/Include/stm32g0b1xx.h) and [ST clock definitions](https://raw.githubusercontent.com/STMicroelectronics/stm32g0xx-hal-driver/master/Inc/stm32g0xx_ll_rcc.h).

| Condition | Observed result | SPI data stores | D+ requested |
| --- | --- | ---: | --- |
| PLL ready | 32021003, normal path | 2,107 | Yes |
| First lock times out | 32020802 on retry, 321,666 entries to D+ | 2,107 | Yes |
| Both locks time out | CPSID I and a self-branch at 080081D0, checked over eight iterations | 0 | No |
| SPI continuously busy | Emulator stops after the 16,384-poll budget with synthetic time frozen outside the waits | 1 | No |

The SPI stop is a harness limit. The double timeout demonstrates a guest error loop. Neither result predicts a physical reset or a return to Update.

## Clock sensitivity

The [scenario calculator](../src/emulation/boot_timeline/estimate.rs) assumes an 8 MHz external oscillator, PLL factors M=1, N=16 and R=2, and a 64 MHz core after the switch. The alternate settings would also yield 64 MHz with a 16 MHz internal source and N=8. SysTick reloads of 15,999 and 63,999 are consistent with 1 ms periods at 16 and 64 MHz. Entry clock and average cycles per instruction (CPI) are free parameters. No frequency was measured.

| Assumed entry MHz | CPI | CPU outside waits (ms) | With display waits (ms) |
| ---: | ---: | ---: | ---: |
| 16 | 1 | 12.13 | 22.13–24.13 |
| 16 | 2 | 24.26 | 34.26–36.26 |
| 64 | 1 | 5.07 | 15.07–17.07 |
| 64 | 2 | 10.15 | 20.15–22.15 |

The calculator applies the entry rate through the first clock request, then 16 MHz until PLL readback. It replaces the 306 entries inside the delays with two idealized five-to-six-period windows. This deliberately loose phase envelope ignores correlation between adjacent waits. These are examples with synthetic peripheral responses, without a statistical or physical error bound.

SPI CR1 0347 selects [PCLK divided by two](https://raw.githubusercontent.com/STMicroelectronics/stm32g0xx-hal-driver/master/Inc/stm32g0xx_ll_spi.h). With the final prescalers at unity this gives 32 MHz and 526.75 µs of pure serial data. The 88,526 entries between the first and last data stores already include the polling and transmit path. The calculator reports serial time separately to avoid counting it twice.

## RF 08 and the physical observations

The [capture window replay](boot-paths.md#rf08-instruction-budgets) also runs the exact linked guest up to two independent instruction limits. Each limit gives the guest the full time from the first state request through USB profile recognition.

The replay checks the linked payload hash against the [trial package record](../tests/fixtures/entry-delay-trial.json). It executes four setup instructions and the verified two-instruction loop 67,108,864 times with only flash mapped. Another 14,631 modeled entries lead to the first D+ request. The first pulse is 602 simulated milliseconds from the later timer start. This synthetic timer has a different origin from the reset count.

A fresh replay stops deliberately after 4,100 instructions with 67,106,816 iterations left. It reaches no RAM or peripheral and emits no USB marker. This illustrates an interrupted prefix without asserting a physical reset.

Under the [entry and clock assumptions](entry-delay-trial.md), the loop alone needs at least 2,097.152 ms. Both historical intervals from the initial GETSTATE request through the Update profile were shorter, at 1,123.636 and [1,125.531 ms](entry-delay-activity.md). This excludes completion of the loop on that path. Flash contents, application entry and the reason for returning to Update remain unknown.

The [five synchronized transfers](after-manifestation.md#where-the-synchronized-captures-diverge) have a minimum separation of 20.742 ms between whole disconnected intervals. Neither endpoint marks application reset. Matching a scenario to that difference cannot identify the entry clock or establish whether RF 08 ran. A useful next measurement would independently identify an application-side event. Another duration-only comparison has the same ambiguity.

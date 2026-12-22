# KeyLab Essential 61 mk3 · native LCD experiment

The third ARM image uses the isolated startup code, a GPIO/SPI driver and the same Rust display and SMALL protocol as the virtual guest. Unicorn starts it at its own reset vector. The application renders the RF mark before the first host transaction. It enables USB IRQ8 and SysTick, then sleeps between foreground passes. The emulator supplies controller and timer events. The native instrument currently runs inside Unicorn. Physical USB, key scanning and LED wiring remain unverified.

## Reproduce

In a configured build shell with the original 1.2.1 build 746 package available, run the following from the lab root. Pass `--firmware PATH` to the CLI for a different copy of the same build. Integration tests accept `KEYLAB_FIRMWARE`. The renderer and simulated endpoints in the library tests work without the vendor package.

```powershell
./build.ps1 test --locked --lib --test small_terminal --test custom_firmware
./build.ps1 test --locked --test board_profile
./build.ps1 run --locked -- lcd-trace
./build.ps1 run --locked -- native-lcd
./build.ps1 run --locked -- rehearse-install
./build.ps1 build --locked --example small_roundtrip
```

The [cross-project test](small-link.md#repeatable-verification) uses the same peer executable. Both Rust ARM images receive the same stream. One receives logical controls through the mailbox. The other sees electrical levels and encoder phases through GPIO, then responds through EP1 packet memory and modeled exceptions. The peer compares responses and the reconstructed LCD after each exchange. The Desktop test independently checks eight static frames and the full repaint after reconnection. The default Custom Rust tab runs the mailbox guest. Use `gui --native` for the USB model.

## Original build 746 evidence

`lcd-trace` writes `out/lcd-trace.json`. Events are in execution order. Each guest write has its PC, address, width and value. Other events record guest delays with synthetic ticks, calls to the transmit function and synthetic readiness supplied by the model. Values in the events are hexadecimal strings except for counts, widths and delay arguments.

- The original SPI handle at 0x20001818 points to SPI1 at 0x40013000. GPIOB alternate function zero is selected for PB3 and PB5. The assumed signal names follow the [STM32G0B1 datasheet](https://www.st.com/resource/en/datasheet/stm32g0b1kb.pdf) and [RM0444](https://www.st.com/resource/en/reference_manual/dm00371828.pdf). The chip is still a candidate.
- PB6 goes high, low, high with two delay requests of 5. PB7 is active-low select. PB4 is high for data. CR1 is 0x0307 before enable and CR2 is 0x1700. In this mode the lab executes the original transmit routine and captures byte writes to 0x4001300C.
- The original application's 58 transfer groups and 2,107 bytes exactly match the fast hook. The synthetic transmitter returns one busy sample per write before reporting TXE. The stalled run must terminate at the model's poll limit. This does not measure the physical SPI rate or verify the original driver's timeout under a real tick.
- LCD command order, the column offset of four, and eight 128-byte vertical pages are checked separately. The independent driver sends a blank first frame followed by the RF waiting screen. Only stock traffic is compared to stock. All 1,024 final native image bytes are compared to the waiting screen of the mailbox guest.

The [startup clock](../src/emulation/lcd_trace/startup_clock.rs) follows the two calls at 0x08009634 and 0x08009644. In the detailed trace each original delay loop first polls with its counter frozen. The loop repeats. The harness then invokes the original SysTick vector as a subroutine between polls, restoring the interrupted CPU registers and keeping the guest RAM changes. SysTick control is 7 and reload is 63999. Both loops return after six increments, consistent with the guest adding one tick to the requested five. The ordinary fast rendering path still skips delays.

At 0x08014814 the guest sets the modeled D+ pull-up bit after all 58 SPI transfers and 2107 bytes. The trace decodes the frame available at that exact instruction. Its digest matches the independent startup logo reference in the firmware execution tests. The stalled SPI run reaches the model's poll limit before this request. Tick injection only covers the two waits. The test models neither continuous interrupts nor elapsed SPI time. A missing USB connection cannot by itself identify the last executed instruction. See the [five physical transfers](after-manifestation.md#where-the-synchronized-captures-diverge).

## Native application

The image uses the existing linker bounds and reset assembly, preserving the first SRAM word. The tests start from MSP and PSP with RAM filled with either A5 or 5A, check the 48-word vector layout and verify the VTOR write. No virtual register window at TIM2 is mapped. Flash is read-only. The driver selects HSI16, clears HSIDIV and removes the inherited AHB and APB prescalers. It polls the clock and SPI flags with finite bounds. It consumes the received byte after each write. The model supplies RXNE and busy transitions. GPIO settling loops and reset delays have no physical calibration.

| Control | Selected row | Input |
| --- | --- | --- |
| Soft key 1 | PB14 | PA9 |
| Soft key 2 | PB14 | PA10 |
| Soft key 3 | PB14 | PA15 |
| Soft key 4 | PB14 | PB8 |
| Encoder push | PB14 | PB9 |
| Central encoder | PC11 | PC9, PC10 |

The original descriptors supply the switch positions and validate the encoder matrix. Native firmware uses three consecutive matching samples per key and two valid phase transitions per detent. A simulated tick supplies the timestamp. Scan cadence and independent physical validation remain open. See the [stock matrix and LED traces](board-profile.md#key-matrix) for pin and routing evidence.

## Simulated USB control endpoint

The laboratory host exercises a subset of [USB 2.0 chapter 9](https://www.usb.org/document-library/usb-20-specification). The default device has zero VID and PID placeholders. EP0 handles control requests, EP1 carries SMALL and EP2 carries USB MIDI. The configuration spans 124 bytes. The first packet carries 64 bytes and the second carries 60. The host also tests requests on either side of that boundary. The host reads the first eight device bytes, sets address 37, reads the complete device descriptor, requests the short and full configuration descriptors and selects configuration 1. It checks configuration, status and interface replies. The address changes after the status ACK. A new SETUP or reset cancels a pending address. Invalid addresses and configurations stall. Reset or deselection disables the diagnostic requests.

Once configured, the native image accepts three vendor requests. All multi-byte fields are little-endian. Each request uses device-to-host vendor type 0xC0, value and index zero, and length 16. The reports are frozen at startup. No request selects a memory address or changes application state.

| Request | Payload |
| --- | --- |
| 0x51 | RF, version 1, fault, transfer count, bus number, u16 bytes, u32 status polls, u32 final status |
| 0x52 | Four u32 values for clock configuration, GPIOB mode masked to pins 3–7, SPI1 CR1 and SPI1 CR2. All zero after failed startup. |
| 0x53 | Bytes 0–3 are RF, version 1 and ASCII B. Bytes 4–5 hold capacity in KiB. Bytes 6–9 hold sales type, DUAL_BANK, nSWAP_BANK and the inferred bank count. The final six bytes are zero. |

The [bank experiment](../src/emulation/native_lcd/bank_probe.rs) uses synthetic inputs for every run. Request 0x53 exists only in the independent guest. It cannot query a KeyLab running the vendor firmware. The guest reads three fixed locations at boot and returns only the fields above. The model recognizes 256 KiB with sales type 1 and 512 KiB with sales type 2 under the candidate [ST HAL interpretation](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_hal_flash.h#L814-L830). Other combinations return zero banks and produce no page map.

The RAM rehearsal checks five possible mappings and an unknown sales type. It tracks each physical page with a unique label to check for aliases or changes outside the application. Under a 256 KiB two-bank profile the current guest and stored programs occupy different banks. Under a 512 KiB two-bank profile they occupy different pages of the same bank. The nSWAP_BANK bit reverses the physical ordering when clear in the dual-bank scenarios. These results cannot identify the actual board configuration.

Faults are 0 for success, 1 for clock failure, 2 for missing TXE, 3 for missing RXNE and 4 for persistent busy. `native-lcd` saves a decoded snapshot to `out/native-lcd.json` and renders `out/native-lcd.png` from bus writes. A reference test invokes the ARM callback with setup words in registers.

The controller test places SETUP bytes in packet memory at 0x40009800, dispatches IRQ8 through the relocated vector table and compares all three IN replies with the reference. It checks rejection of a vendor OUT and a truncated SETUP, recovery from stall and reset during a partial SMALL message. The model applies EP0 status toggles after a single register write. Register layout follows the candidate [CMSIS header](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g0b1xx.h) and [ST USB definitions](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_ll_usb.h). The guest requests HSI48 and waits up to 8,192 polls for readiness. It selects USBSEL 0 even when the initial value was 2. IRQ8 remains masked after an HSI48 timeout. A separate HSI16 display fault can still be reported through the simulated USB clock. The default guest leaves the D+ pull-up disabled. Physical USB clock availability, exception entry, NVIC delivery and device discovery by an operating system remain unverified.

## SMALL over bulk USB

| Endpoint | Purpose | Packet memory offset | Maximum packet |
| --- | --- | --- | --- |
| 0x01 | SMALL request or fragment | 0x100 | 64 bytes |
| 0x81 | Capabilities, acknowledgement or rejection | 0xC0 | 64 bytes, protocol limit 42 |

The host checks both endpoint descriptors. One complete Present request is 1,047 bytes and takes 17 OUT packets at full packet size. The receiver uses the declared message length across fragments. The ISR acknowledges completion and leaves both directions in NAK while the foreground owns the packet. It never draws the LCD. The foreground reopens OUT for partial input or submits an IN reply for a completed request. No new request can overwrite a pending reply. A reset during drawing invalidates the reply and schedules another pass to restore the RF screen. An unread reply or partial message expires after 2,000 simulated ticks without a complete transaction. The host checks flow control before, during and after service.

## Music and lights

Run `./build.ps1 run --locked -- gui --native` or use **OpenNativeLab.cmd**. The Custom Rust tab displays the last USB MIDI event as three hexadecimal bytes. Strike a key near the front for higher velocity. The virtual host sends pad feedback when the pointer presses a pad. Use the [local emulator connection](small-link.md) to test screen updates and the soft key colors simultaneously. MIDI stays inside the emulator. There is no synthesizer or OS MIDI port.

| Interface | USB endpoint | Packet memory | Use |
| --- | --- | --- | --- |
| 0 | 0x01 and 0x81 | 0x100 and 0xC0 | SMALL |
| 1 | EP0 | Shared control buffers | Audio Control |
| 2 | 0x02 | 0x180 | MIDI host feedback |
| 2 | 0x82 | 0x140 | Keyboard notes |

The [MIDI firmware](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/midi.rs) implements one USB MIDI 1.0 cable. The descriptor layout follows the [Audio Control and MIDI Streaming definitions](https://github.com/hathach/tinyusb/blob/master/src/device/usbd.h). The lab uses SET_INTERFACE for interface 0 to end SMALL without resetting the musical endpoint. Resetting the entire USB bus clears both. Each MIDI transaction holds up to 16 four-byte events. A 128-event queue preserves note order when the host delays reads. Overflow discards the backlog, queues All Notes Off on channel 1 and suppresses held contacts until release. Lossless delivery depends on host service.

Once MIDI is configured, SysTick selects all 16 rows using GPIOC BSRR writes and samples GPIOD after 16 NOPs per row. The emulator checks the output mode, pull-ups and exact sequence before supplying each active-low sample. Electrical settling and contact debounce need calibration. Two contacts per key yield notes 36 through 96 on channel 1. Build 746 provided white and black key reference points for 15 simulated intervals from 1 through 100 ms. The ARM build interpolates a lookup table at compile time. The performance input test compares these pairs against the stock application. Timing outside the samples is approximate. This is a single cable with no DIN, DAW or ALV routing.

The [light controller](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/lights.rs) packs six weighted bit planes per channel for twelve RGB lamps. Bits 0 through 3 track the four SMALL colors. Bits 4 through 11 represent pads in note order 40–43 then 36–39. A host Note On on channel 10 sets a cyan level proportional to velocity. Note Off and zero velocity extinguish it. This is a lab feedback convention. The [LED driver](https://github.com/kalexis1994/MK3E-firmware/blob/v0.0.17/native-firmware/src/led_bus.rs) places the four soft keys in slots 9, 8, 7, 6 and the pads in slots 25, 24, 23, 22, 32, 33, 34, 35. The other 24 slots stay dark.

The model checks PC6 AF1, TIM3 channel 1, DMA channel 4 and DMAMUX request 32. At nominal 16 MHz the timer period is 20 ticks and compares are 5 and 10. This approximates the original pulse widths at an assumed 64 MHz. The [decoder](../src/emulation/native_lcd/led_bus.rs) reads the 1,034 halfwords from emulated SRAM, checks the prefix and reconstructs 36 GRB colors. The GUI uses these decoded colors after comparison with the planes. The lab normally completes DMA immediately. A fault test withholds completion while SMALL and matrix scanning continue. No physical edges, end-of-transfer latch, pressure scanning or LED hardware have been verified.

Tests exercise all 61 notes and releases while the SMALL reply is waiting, MIDI during an LCD write, delayed host reads, stale keys after bus reset, invalid feedback, lamps-only packets and timeout. Every Present in the RackForge peer also checks a note pair and compares the four soft colors to the original mailbox guest.

## Interrupt model

The lab seeds a running SysTick, enabled and pending IRQs 8, 15 and 30, and pending SysTick and PendSV bits. While interrupts are masked, native startup stops SysTick, disables and clears the NVIC lines and issues the two system exception clear commands. The harness checks the commands and the final enable mask at the first sleep. Its ICSR model records the last write. It cannot reproduce a real loader or a peripheral that reasserts a pending IRQ. Register names follow [Arm CMSIS for Cortex-M0+](https://github.com/ARM-software/CMSIS_5/blob/develop/CMSIS/Core/Include/core_cm0plus.h).

The lab models privileged thread mode on MSP, one interrupt at a time. It checks USB masks, NVIC enable and pending state, PRIMASK and the relocated vector. The model stacks R0–R3, R12, LR, PC and xPSR, sets IPSR, executes the ARM handler and verifies EXC_RETURN 0xFFFFFFF9 and the saved registers before restoring the thread. See the [Arm Cortex-M0+ guide](https://documentation-service.arm.com/static/5f04abc8dbdee951c1cdc9f7#page=33). Unicorn runs the handler instructions. The lab supplies stacking, unstacking, event wakeups and the interrupt schedule.

SysTick uses a nominal 16 MHz clock and reload 15,999. Panel inputs advance by explicit simulated ticks. LCD timing and instruction counts do not generate wall-clock ticks. Tests cover masked pending interrupts, one-sample bounce, long press, an abandoned IN, a partial message, and a USB reset interrupting an active LCD write. Physical interrupt arbitration, nesting, simultaneous controller events, physical clock selection and electrical timing remain open.

## USB state at startup

After selecting HSI48, the driver configures CRS automatic trimming against USB start-of-frame packets using the [ST clock definitions](https://github.com/STMicroelectronics/stm32g0xx-hal-driver/blob/master/Inc/stm32g0xx_hal_rcc_ex.h#L464-L503). It powers up the analog transceiver while holding USBRST, waits 96 NOP instructions, releases reset, clears pending flags and arms interrupts. This follows [RM0444 section 37.5.2](https://www.st.com/resource/en/reference_manual/rm0444-stm32g0x1-advanced-armbased-32bit-mcus-stmicroelectronics.pdf) and the 1 µs startup limit in [DS13560](https://www.st.com/resource/en/datasheet/stm32g0b1kb.pdf#page=123) for the candidate MCU. The lab checks register writes and the emitted delay instructions. It does not measure clock error or synchronization.

The default startup image retains zero VID and PID and leaves D+ off. The [private USB experiment](usb-identity.md) enables the simulated pull-up only after clock setup. A separate Unicorn instance calls the compiled pull-up function locally, tests a second bus reset after the first eight descriptor bytes, performs simulated enumeration, reads the bank diagnostic and disconnects. Another instance checks that a clock timeout prevents attachment. This is a driver test. The function has no USB command binding. No driver was attached to a physical host.

The new application holds the candidate USB controller in peripheral reset during clock setup. It releases reset after selecting HSI48 and enabling the bus clock. The timeout case leaves the peripheral in reset and IRQ8 disabled. The experiment uses the APBRSTR1 register and USBRST bit in [ST's STM32G0B1 header](https://github.com/STMicroelectronics/cmsis-device-g0/blob/master/Include/stm32g0b1xx.h). The default build keeps the pull-up disabled.

The MSP scenario starts with PRIMASK clear and inactive USB. The PSP scenario starts with PRIMASK set, stale state on EP0, EP1 and EP2, nonzero packet memory, a nonzero address and the D+ pull-up set. Both check for a fresh address, empty endpoint state and the expected pull-up policy before simulated enumeration. The model supplies reset effects for those registers. It does not measure physical disconnect timing, board reset behavior or the original loader's state.

### Interrupt priorities and sleep at handoff

The MIDI code assumes that SysTick and USB IRQ8 cannot preempt each other. A previous build inherited both priority fields. It also inherited core sleep settings, which could prevent foreground processing after a handler returned. Before enabling either interrupt, the independent ARM code now clears the sleep-on-exit, deep sleep and event-on-pending bits and assigns equal priority to the two interrupts. Tests seed opposite priority orders and verify the neighboring fields are unchanged. The emulator checks the register contract before interrupt enable and at first sleep. It does not reproduce the physical power modes or nested execution.

The clock model delays HSI16 readiness, system clock switching and HSI48 readiness independently. It tests a running USB oscillator, readiness on the final allowed poll and a timeout one poll later. The timeout keeps the USB peripheral in reset with IRQ8 masked and D+ off. The LCD path still works. When the system clock switch stalls instead, the synthetic USB clock can still support a diagnostic error reply without an LCD transfer. Poll counts do not predict elapsed hardware time. The pre-existing firmware on the keyboard was not changed.

## Installation rehearsal

Run `rehearse-install` for a RAM-only flash experiment. The model starts with build 746, synthetic bytes before the application and six virtual presets generated by the original application inside an otherwise sentinel-filled storage region. The 2 KiB page scenario changes ten pages for the default build. The lab compares every incomplete page prefix with the expected image, replays the stock bytes and verifies the entire model. It then boots the complete readback twice with different stack selections and RAM fills, checks the LCD, SysTick, enumeration, diagnostics, SMALL Hello, MIDI notes and pad feedback, and restores the baseline. A 4 KiB page scenario fails because the application start shares a page with the preceding region.

The [paired USB captures](hardware-validation.md#normal-and-update-mode-on-the-same-unit) supply the observed update transfer limit. The current image has 19,028 application bytes in 297 full 64-byte blocks and a final 20-byte block. Before every block it checks that the incomplete readback differs from the intended application. It compares the final flash buffer against the independent page model and boots only the exact new payload length. Old bytes beyond that length cannot satisfy vector validation.

The 2 KiB stride agrees with the [stock storage experiment](board-profile.md#storage-geometry-from-the-original-application). The model uses aligned 8-byte programming units and leaves the final partial unit padded with erased bytes. It checks 298 native prefixes and separately reconstructs the stock baseline with 3,022 blocks and four padding bytes. Erase policy and padding are modeling assumptions. The experiment does not reproduce MIDI Control Center framing, loader decisions or power loss inside a block. The ELF contains symbols and linked ARM code for the emulator. It is unsuitable for MIDI Control Center.

## Installation status

The owner reports that MIDI Control Center previously completed a modified update on this unit, the application failed to boot, and the official package restored operation. The earlier image and loader transcript were unavailable. This is useful evidence of one recovery. The current experiment has no loader image, verified erase geometry, verified silicon identity, verified update acceptance or recovery test for this build. The [official update procedure](https://support.arturia.com/hc/en-us/articles/4405748009362-MIDI-Control-Center-MCC-Firmware-Update) describes vendor updates. No custom updater package is produced. Keep `flash_ready` false.

Open hardware questions include contact settling, pad sensor inputs, LED output timing, clock accuracy, erase geometry and bootloader handoff. Independent evidence of the board and loader is still needed to assess installation.

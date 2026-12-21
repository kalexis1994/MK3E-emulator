# A visible execution marker in the emulator

The control experiment uses the original 1.2.1 build 746 application. A second experiment runs an isolated ARM renderer with a previously initialized panel. The marker is a pair of opposite-polarity labels in the top eight rows. M0 and M1 encode the sampled PRIMASK. MSP and PSP identify the selected stack in the privileged Thread mode scenarios tested. Sampling happens at different points in the two experiments.

## Stock A/B test

Run `cargo run --offline --locked -- --output out/attachment-study stock-marker`. Compare `stock-baseline.png`, `stock-marker.png` and `stock-marker.json`.

The [test callback](../src/emulation/lcd_trace/stock_marker.rs) operates in the emulator host. Two fresh CPUs run the same application from reset. During the second run the callback samples the registers at the first logo page. It verifies the source against the baseline and temporarily replaces 128 bytes of emulated SRAM. The original SPI routine sends that page. The callback restores and reads back the original buffer before the second logo page. The earlier display clear has a separate source and remains unchanged.

The observed label was RF M0 MSP. The test compared every application instruction address through the pull-up store, all traced events and the decoded frame. Both runs recorded 321,158 instruction entries, 58 transfers, 2,107 display bytes and two six-tick delays. Only transfer 37 changed, by 102 data bytes. The last seven pages matched exactly. Host callback work is outside the guest instruction count.

This establishes where a diagnostic can produce visible output while preserving the modeled application path. It provides no evidence that a modified application was executed on hardware. The stock image and update package remain unchanged. The loader is outside the model.

## Independent ARM control

Run `cargo run --offline --locked -- --output out/attachment-study warm-display`. The [isolated guest](../warm-display-probe/src/main.rs) samples PRIMASK and CONTROL at entry. The [emulator](../src/emulation/native_lcd/gpio_display_probe/warm/machine.rs) supplies the final GPIO state from the stock application replay. This is a hypothesis about a warm panel. The actual Update pin state, controller address mode, power, contrast and optical visibility are unknown.

The guest requires an idle compatible GPIO configuration. It sends three command bytes and one 128-byte page through modeled pins. It leaves LCD reset alone. USB, SPI hardware, DMA, SysTick and the system register page are unmapped for this guest. The stock application fixture runs separately. On this build the first command completes at instruction 306. For M0 MSP the final byte is sampled at 34,548 and chip select is released at 34,565. These counts represent emulator events without a wall-clock conversion.

Eight runs cover two masks, two stacks and two fills of stack RAM. Five incompatible pin or clock states stop without register writes. Five interrupted runs stop before the first command, first data byte, first half, last byte or release of chip select. The last case can have all data bits visible even though the bus trace is incomplete.

## Interpretation

The [optical check](../src/emulation/native_lcd/gpio_display_probe/warm/optical.rs) uses exact normalized page bytes. It requires an unmarked baseline, changes in both halves, a changed last column and a complete inverse copy. In an earlier design the last two columns matched the logo background. The revised final column makes all 128 bytes necessary on the stock, fully light and fully dark test backgrounds. A stationary image and 1,024 single-bit corruptions of the M0 MSP sample were rejected. This check does not process camera footage.

The [regression test](../tests/warm_display.rs) verifies that both paths produce the same pixels for M0 MSP. A fresh visible transition can support execution through the display path. A stale image, a partial stripe or silence cannot resolve application entry. Even a full stripe cannot identify the precise loader branch, guarantee a completed bus transaction or establish USB operation. Neither command opens a physical device or produces an installable update.

//! Conditional scenarios for build 746. Hook counts are not silicon cycles.
use super::observer::{Event, Observation};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

const HSI_MHZ: u32 = 16;
const ASSUMED_HSE_MHZ: u32 = 8;

fn delays(events: &[Event]) -> Result<u64> {
    let windows: Vec<_> = events
        .iter()
        .filter(|e| matches!(e.name, "delay_start" | "delay_end"))
        .collect();
    ensure!(windows.len() == 4, "Expected two reset delays");
    let mut instructions = 0;
    for pair in windows.chunks_exact(2) {
        ensure!(
            pair[0].name == "delay_start"
                && pair[1].name == "delay_end"
                && pair[1].instructions > pair[0].instructions,
            "Unpaired delay"
        );
        instructions += pair[1].instructions - pair[0].instructions;
    }
    Ok(instructions)
}

pub(super) fn scenarios(data: &Observation) -> Result<Value> {
    let first = |name: &str| {
        data.events
            .iter()
            .find(|e| e.name == name)
            .with_context(|| format!("Missing {name}"))
    };
    let last = |name: &str| {
        data.events
            .iter()
            .rev()
            .find(|e| e.name == name)
            .with_context(|| format!("Missing {name}"))
    };
    let hsi = first("clock_request")?;
    let pll = first("clock_readback")?;
    let final_clock = last("clock_request")?;
    let spi = first("spi_enabled")?;
    let config = last("pll_config")?.value;
    let reload = last("systick_reload")?.value;
    ensure!(
        hsi.value == 0
            && config & 3 == 3
            && config & (1 << 28) != 0
            && pll.value & 0xf3f == 0x12
            && final_clock.value & 0x7f3f == 0x12
            && last("systick_control")?.value == 7
            && first("systick_reload")?.value == 15999,
        "Unsupported clock or timer configuration"
    );
    let divider = ((config >> 4) & 7) + 1;
    let multiplier = (config >> 8) & 127;
    let output_divider = ((config >> 29) & 7) + 1;
    let core_mhz = ASSUMED_HSE_MHZ * multiplier / (divider * output_divider);
    ensure!(
        core_mhz == 64 && reload + 1 == core_mhz * 1000,
        "Unexpected timer period"
    );
    let spi_divider = 2u32 << ((spi.value >> 3) & 7);
    let spi_mhz = f64::from(core_mhz) / f64::from(spi_divider);
    let wire_us = (data.lcd_bytes * 8) as f64 / spi_mhz;
    let markers = [
        hsi.instructions,
        last("pll_config")?.instructions,
        pll.instructions,
        final_clock.instructions,
        first("delay_start")?.instructions,
        last("delay_end")?.instructions,
        spi.instructions,
        first("first_lcd_byte")?.instructions,
        last("last_lcd_byte")?.instructions,
        first("usb_clock_gate")?.instructions,
        data.instructions,
    ];
    ensure!(
        markers.windows(2).all(|pair| pair[0] < pair[1]),
        "Unexpected startup order"
    );
    let wait_instructions = delays(&data.events)?;
    let post_pll = data.instructions - pll.instructions - wait_instructions;
    let display_span = last("last_lcd_byte")?.instructions - first("first_lcd_byte")?.instructions;
    let mut cases = Vec::new();
    for entry_mhz in [HSI_MHZ, core_mhz] {
        for cycles_per_instruction in [1., 2.] {
            let cpu_us = cycles_per_instruction
                * (hsi.instructions as f64 / f64::from(entry_mhz)
                    + (pll.instructions - hsi.instructions) as f64 / f64::from(HSI_MHZ)
                    + post_pll as f64 / f64::from(core_mhz));
            let display_us = cycles_per_instruction * display_span as f64 / f64::from(core_mhz);
            ensure!(
                display_us >= wire_us,
                "SPI would require additional wait modeling"
            );
            // Six observed ticks per delay. Allow up to one period of phase per wait.
            // This envelope ignores correlation between the two adjacent delays.
            cases.push(json!({"entry_mhz":entry_mhz,"assumed_cycles_per_instruction":cycles_per_instruction,
                "cpu_outside_delays_us":cpu_us,"lcd_write_span_us":display_us,
                "including_delay_phase_envelope_us":[cpu_us+10000.,cpu_us+12000.]}));
        }
    }
    Ok(
        json!({"physical_timing_verified":false,"assumed_hse_mhz":ASSUMED_HSE_MHZ,
        "hsi_mhz":HSI_MHZ,"core_after_switch_mhz":core_mhz,"spi_mhz":spi_mhz,
        "spi_wire_only_us":wire_us,"lcd_write_span_instructions":display_span,
        "replaced_delay_instructions":wait_instructions,"scenarios":cases}),
    )
}

//! Build 746 observations, with a candidate STM32G0 interpretation kept separate.
mod flash;
pub(super) use flash::storage_experiment;
mod hardware;
use super::{
    board::initialize_board,
    cortex_m::{Processor, invoke, read_word},
    startup_probe,
};
use crate::firmware::{ApplicationImage, memory_layout::MUSICAL_COUNTER, routines::Routine};
use anyhow::{Context, Result, ensure};
pub(super) use hardware::encode_lights;
use serde_json::{Value, json};

const PORT_D_PULLS: u64 = 0x5000_0c0c;
const REGISTER_PROBES: [(&str, u64); 6] = [
    ("TIM2_CR1", MUSICAL_COUNTER),
    ("GPIOD_PUPDR", PORT_D_PULLS),
    ("RCC_CR", 0x4002_1000),
    ("DMAMUX_C0CR", 0x4002_0800),
    ("SPI1_CR1", 0x4001_3000),
    ("ADC_ISR", 0x4001_2400),
];

pub fn inspect_board_profile(image: &ApplicationImage) -> Result<Value> {
    let mut cpu = initialize_board(image)?;
    let accesses = &cpu.get_data().trace.register_accesses;
    let mut registers = serde_json::Map::new();
    for (name, address) in REGISTER_PROBES {
        let key = format!("0x{address:08X}");
        let access = accesses
            .get(&key)
            .with_context(|| format!("Missing startup access at {key}"))?;
        registers.insert(
            name.into(),
            json!({
                "address": key,
                "first_pc": format!("0x{:08X}", access.first_program_counter),
                "reads": access.reads,
                "writes": access.writes
            }),
        );
    }
    let pulls = read_word(&cpu, PORT_D_PULLS)?;
    let pull_up_pins: Vec<_> = (0..16)
        .filter(|pin| (pulls >> (pin * 2)) & 3 == 1)
        .collect();
    let irq = |index: usize| {
        let start = (16 + index) * 4;
        u32::from_le_bytes(image.bytes()[start..start + 4].try_into().unwrap())
    };
    let tim2_configured = accesses[&format!("0x{MUSICAL_COUNTER:08X}")].writes > 0;
    let hardware = hardware::inspect(image, &mut initialize_board(image)?)?;
    let irq_reads = trace_timer_handler(&mut cpu, irq(15))?;
    let tim2_active =
        tim2_configured && irq(15) != irq(0) && irq_reads.iter().all(|&reads| reads > 0);
    let matches_b1 = tim2_active && irq(8) != 0 && irq(9) != 0 && irq(30) != 0 && irq(31) == 0;
    Ok(json!({
        "build": 746,
        "hardware":hardware,
        "storage_trace":storage_experiment(image)?.0,
        "evidence": "stock application under emulated peripheral readiness",
        "observed_registers_with_g0_names": registers,
        "port_d_pull_up_pins": pull_up_pins,
        "vector_words_by_irq": ([0, 1, 8, 9, 15, 30, 31].map(|index| json!({
            "irq": index,
            "word": format!("0x{:08X}", irq(index))
        }))),
        "irq15_reads": {
            "TIM2_DIER": irq_reads[0],
            "TIM2_SR": irq_reads[1],
            "TIM2_CNT": irq_reads[2]
        },
        "interpretation": {
            "candidate": matches_b1.then_some("STM32G0B1"),
            "tim2_accessed_by_startup_and_irq15": tim2_active,
            "exact_mcu_confirmed": false,
            "package_confirmed": false,
            "physical_flash_size_confirmed": false
        },
        "isolated_startup_probe": startup_probe::verify(image.bytes())?,
        "flash_ready": false
    }))
}

// Call the handler as a subroutine with no pending timer events. Discard the
// startup trace first so initialization cannot account for the observed reads.
fn trace_timer_handler(cpu: &mut Processor, vector: u32) -> Result<[usize; 3]> {
    ensure!(vector & 1 == 1, "Missing Thumb handler for IRQ15");
    let handler = Routine {
        name: "IRQ15",
        address: u64::from(vector & !1),
    };
    cpu.mem_write(MUSICAL_COUNTER + 0x0c, &0u32.to_le_bytes())?;
    cpu.mem_write(MUSICAL_COUNTER + 0x10, &0u32.to_le_bytes())?;
    cpu.get_data_mut().trace.register_accesses.clear();
    invoke(cpu, handler, &[])?;
    let accesses = &cpu.get_data().trace.register_accesses;
    Ok([0x0c, 0x10, 0x24].map(|offset| {
        let address = MUSICAL_COUNTER + offset;
        accesses
            .get(&format!("0x{address:08X}"))
            .map_or(0, |access| access.reads)
    }))
}

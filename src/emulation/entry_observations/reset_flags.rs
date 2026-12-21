//! Synthetic flag injections in build 746, from application reset through
//! scheduler entry and the virtual host's normal USB enumeration callbacks.
use crate::{
    display::{PanelTransfer, startup_frame},
    emulation::{
        cortex_m::{create_processor, read_word, run_until},
        peripheral_registers,
        reset_sequence::boot_on,
        virtual_usb::VirtualUsb,
    },
    firmware::{
        ApplicationImage,
        routines::{MAIN, START_SCHEDULER},
    },
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

// Candidate STM32G0B1 register layout from ST's CMSIS device header.
const RCC_CSR: u64 = 0x4002_1060;
const RCC_CR: u64 = 0x4002_1000;
const WWDG: u64 = 0x4000_2c00;
const IWDG: u64 = 0x4000_3000;

#[derive(PartialEq)]
struct ObservableOutput {
    startup: Vec<PanelTransfer>,
    device: Option<[u8; 18]>,
    configuration: Vec<u8>,
    ports: Value,
}

fn run(image: &ApplicationImage, name: &str, flags: u32) -> Result<(ObservableOutput, Value)> {
    let mut cpu = create_processor(image)?;
    peripheral_registers::install(&mut cpu)?;
    cpu.mem_write(RCC_CSR, &flags.to_le_bytes())?;
    ensure!(read_word(&cpu, RCC_CSR)? == flags, "Reset flag seed failed");
    let mut cpu = boot_on(cpu, image, false)?;
    run_until(&mut cpu, MAIN.address, START_SCHEDULER.address)?;
    cpu.get_data_mut().trace.finish_initialization();
    let mut usb = VirtualUsb::default();
    usb.enumerate(&mut cpu)?;
    let trace = &cpu.get_data().trace;
    let activity = |base: u64, bytes: u64| {
        let (mut reads, mut writes) = (0, 0);
        for addr in base..base + bytes {
            if let Some(record) = trace.register_accesses.get(&format!("0x{addr:08X}")) {
                reads += record.reads;
                writes += record.writes;
            }
        }
        (reads, writes)
    };
    let (clock_reads, clock_writes) = activity(RCC_CR, 4);
    ensure!(
        clock_reads > 0 && clock_writes > 0,
        "RCC observation control missing"
    );
    let (flag_reads, flag_writes) = activity(RCC_CSR, 4);
    let (_, window_writes) = activity(WWDG, 0x10);
    let (_, independent_writes) = activity(IWDG, 0x18);
    startup_frame(&trace.initialization)?;
    let state = json!({
        "seed":name, "initial_csr":flags, "final_csr":read_word(&cpu,RCC_CSR)?,
        "csr_reads":flag_reads, "csr_writes":flag_writes,
        "wwdg_writes":window_writes, "iwdg_writes":independent_writes,
        "control_clock_reads":clock_reads,"control_clock_writes":clock_writes,
    });
    let observed = ObservableOutput {
        startup: trace.initialization.clone(),
        device: usb.descriptor,
        configuration: usb.configuration,
        ports: serde_json::to_value(usb.ports)?,
    };
    Ok((observed, state))
}

pub(super) fn compare(image: &ApplicationImage) -> Result<Value> {
    let (reference, baseline) = run(image, "clear", 0)?;
    let physical: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/physical-usb.json"))?;
    ensure!(
        physical["device"] == json!(reference.device)
            && physical["configuration"] == json!(reference.configuration),
        "Normal USB descriptors differ from the captured reference"
    );
    let mut runs = vec![];
    // One bit at a time isolates dependencies. These are not reset waveforms.
    for (name, bit) in [
        ("option_load", 25),
        ("pin", 26),
        ("power", 27),
        ("software", 28),
        ("independent_watchdog", 29),
        ("window_watchdog", 30),
        ("low_power", 31),
    ] {
        let (output, mut sample) = run(image, name, 1 << bit)?;
        sample["same_lcd"] = json!(reference.startup == output.startup);
        sample["same_usb"] = json!(
            reference.device == output.device
                && reference.configuration == output.configuration
                && reference.ports == output.ports
        );
        runs.push(sample);
    }
    Ok(json!({"baseline":baseline,"isolated_flags":runs,
        "normal_usb_matches_capture":true,"lcd_transfers":reference.startup.len(),
        "scope":"stock_application_reset_to_virtual_enumeration","hardware_reset_flags_observed":false}))
}

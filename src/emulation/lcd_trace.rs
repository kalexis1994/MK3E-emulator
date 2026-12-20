//! Execute the original SPI routine with a bounded synthetic transmitter.
//! Compare every physical-register write group with the ordinary fast hook.
use super::{
    board::initialize_board,
    cortex_m::{read_word, run_until},
    execution_trace::MachineState,
    hardware_hooks::stop_on_error,
    lcd_bus::*,
    peripheral_registers,
    reset_sequence::boot_to_main,
};
use crate::firmware::{ApplicationImage, routines::*};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use unicorn_engine::{HookType, MemType, RegisterARM, Unicorn};

#[derive(Default)]
pub(super) struct Trace {
    events: Vec<Value>,
    bus: Bus,
    calls: usize,
}
impl Trace {
    pub(super) fn delay(&mut self, ms: u32) {
        self.events
            .push(json!({"kind":"skipped_delay","argument":ms}));
    }
    pub(super) fn synthetic(&mut self, address: u64, value: u32) {
        self.events.push(json!({"kind":"synthetic_read","address":format!("{address:08X}"),"value":format!("{value:08X}")}));
    }
}

type Cpu<'a> = Unicorn<'a, MachineState>;

pub(super) fn begin(cpu: &mut Cpu<'_>) -> Result<()> {
    let handle = cpu.reg_read(RegisterARM::R0)?;
    let port = read_word(cpu, handle)?;
    let pins = read_word(cpu, GPIO + 0x10)?;
    let size = cpu.reg_read(RegisterARM::R2)?;
    ensure!(
        u64::from(port) == SPI && (1..=128).contains(&size),
        "Unexpected SPI request"
    );
    let lcd = cpu.get_data_mut().lcd.as_mut().unwrap();
    lcd.calls += 1;
    lcd.events.push(json!({"kind":"send","handle":format!("{handle:08X}"),"base":format!("{port:08X}"),"pins":format!("{pins:04X}"),"bytes":size}));
    Ok(())
}

fn access(
    cpu: &mut Cpu<'_>,
    access: MemType,
    address: u64,
    width: usize,
    value: u32,
) -> Result<()> {
    let pc = cpu.reg_read(RegisterARM::PC)?;
    let trace = cpu.get_data_mut().lcd.as_mut().unwrap();
    if access == MemType::READ {
        let status = trace.bus.status()?;
        trace.synthetic(address, status);
        cpu.mem_write(address, &status.to_le_bytes())?;
    } else {
        trace.events.push(json!({"kind":"guest_write","pc":format!("{pc:08X}"),"address":format!("{address:08X}"),"width":width,"value":format!("{value:08X}")}));
        trace.bus.write(address, width, value)?;
    }
    Ok(())
}

fn run(image: &ApplicationImage, stalled: bool) -> Result<Trace> {
    let mut cpu = boot_to_main(image)?;
    peripheral_registers::install(&mut cpu)?;
    let mut trace = Trace::default();
    trace.bus.stalled = stalled;
    cpu.get_data_mut().lcd = Some(Box::new(trace));
    for (start, end) in [
        (0x40021000, 0x400213ff),
        (0x50000000, 0x50001fff),
        (SPI, SPI + 0x3ff),
        (0x40003800, 0x40003fff),
        (STATUS, STATUS),
    ] {
        let hook = if start == STATUS {
            HookType::MEM_READ
        } else {
            HookType::MEM_WRITE
        };
        cpu.add_mem_hook(hook, start, end, |cpu, kind, address, width, value| {
            let r = access(cpu, kind, address, width, value as u32);
            stop_on_error(cpu, r);
            true
        })?;
    }
    run_until(&mut cpu, MAIN.address, START_SCHEDULER.address)?;
    let trace = *cpu.get_data_mut().lcd.take().unwrap();
    trace.bus.finish()?;
    Ok(trace)
}

pub fn trace_display(image: &ApplicationImage) -> Result<Value> {
    let trace = run(image, false)?;
    let Err(stalled) = run(image, true) else {
        anyhow::bail!("SPI succeeded without ready");
    };
    ensure!(
        stalled.to_string().contains("SPI status budget exhausted"),
        "Unexpected stalled-bus result: {stalled}"
    );
    let mut reference = initialize_board(image)?;
    let wiring = super::panel_inputs::PanelInputs::connect(&mut reference)?.lcd_wiring();
    let expected = &reference.get_data().trace.initialization;
    ensure!(
        trace.calls == expected.len() && &trace.bus.transfers == expected,
        "SPI bytes differ from fast hook"
    );
    let tx_bytes = trace
        .events
        .iter()
        .filter(|e| e["address"] == "4001300C")
        .count();
    Ok(json!({
        "summary":{
            "calls":trace.calls,
            "events":trace.events.len(),
            "tx_bytes":tx_bytes,
            "status_reads":trace.bus.polls,
            "matches_fast_hook":true,
            "stalled_bus_stopped":true,
            "reset":trace.bus.reset
        },
        "wiring":wiring,
        "events":trace.events
    }))
}

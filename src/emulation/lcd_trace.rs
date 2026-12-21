//! Execute the original SPI routine with a bounded synthetic transmitter.
//! Compare every physical-register write group with the ordinary fast hook.
pub(super) mod startup_clock;
mod stock_marker;
use super::{
    board::initialize_board,
    cortex_m::{Processor, read_word},
    execution_trace::MachineState,
    hardware_hooks::stop_on_error,
    lcd_bus::*,
    peripheral_registers,
    reset_sequence::boot_to_main,
};
use crate::{display::startup_frame, firmware::ApplicationImage};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
pub use stock_marker::check_stock_marker;
pub(crate) use stock_marker::compare_logo_images;
pub(crate) use stock_marker::verify_rust_display;
use unicorn_engine::{HookType, MemType, RegisterARM, Unicorn};

const USB_CONTROL: u64 = 0x4000_5c40;
pub(super) const USB_BCDR: u64 = 0x4000_5c58;
pub(super) const DPLUS_PULLUP: u32 = 1 << 15;

#[derive(Default)]
pub(super) struct Trace {
    events: Vec<Value>,
    bus: Bus,
    calls: usize,
    attachment: Option<Value>,
}
impl Trace {
    pub(super) fn synthetic(&mut self, address: u64, value: u32) {
        self.events.push(json!({"kind":"synthetic_read","address":format!("{address:08X}"),"value":format!("{value:08X}")}));
    }
}

type Cpu<'a> = Unicorn<'a, MachineState>;

pub(super) fn begin(cpu: &mut Cpu<'_>) -> Result<()> {
    let handle = cpu.reg_read(RegisterARM::R0)?;
    let port = read_word(cpu, handle)?;
    let pins = read_word(cpu, GPIO + 0x10)?;
    let source = cpu.reg_read(RegisterARM::R1)?;
    let size = cpu.reg_read(RegisterARM::R2)?;
    ensure!(
        u64::from(port) == SPI && (1..=128).contains(&size),
        "Unexpected SPI request"
    );
    let lcd = cpu.get_data_mut().lcd.as_mut().unwrap();
    lcd.calls += 1;
    lcd.events.push(json!({"kind":"send","source":format!("{source:08X}"),"handle":format!("{handle:08X}"),"base":format!("{port:08X}"),"pins":format!("{pins:04X}"),"bytes":size}));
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
        if address == USB_BCDR && value & DPLUS_PULLUP != 0 {
            ensure!(
                trace.attachment.is_none(),
                "Repeated USB attachment request"
            );
            let frame = startup_frame(&trace.bus.transfers)?;
            trace.attachment = Some(json!({
                "startup_frame_sha256": format!("{:x}", Sha256::digest(frame.bytes())),
                "pc": format!("{pc:08X}"),
                "completed_spi_transfers": trace.bus.transfers.len(),
                "lcd_bytes": trace.events.iter().filter(|e| e["address"] == "4001300C").count(),
                "delay_ticks": trace.events.iter().filter_map(|e| e["ticks"].as_u64()).collect::<Vec<_>>(),
                "physical_timing_verified": false
            }));
        }
        trace.bus.write(address, width, value)?;
    }
    Ok(())
}

/// A modeled stock application fixture. The physical loader state is unknown.
pub(super) struct WarmPanel {
    pub clock: u32,
    pub modes: u32,
    pub output_type: u32,
    pub levels: u32,
    pub frame: crate::display::Framebuffer,
}

pub(super) fn warm_panel(image: &ApplicationImage) -> Result<WarmPanel> {
    let mut cpu = boot_to_main(image)?;
    prepare(&mut cpu, false)?;
    startup_clock::run_startup(&mut cpu, crate::firmware::routines::MAIN.address)?;
    let trace = cpu.get_data().lcd.as_ref().unwrap();
    trace.bus.finish()?;
    ensure!(trace.attachment.is_some(), "Stock startup incomplete");
    Ok(WarmPanel {
        clock: read_word(&cpu, 0x4002_1034)?,
        modes: read_word(&cpu, GPIO)?,
        output_type: read_word(&cpu, GPIO + 4)?,
        levels: read_word(&cpu, GPIO + 0x10)?,
        frame: startup_frame(&trace.bus.transfers)?,
    })
}

fn run(image: &ApplicationImage, stalled: bool) -> Result<Trace> {
    run_from_main(boot_to_main(image)?, stalled)
}

pub(super) fn run_from_main(mut cpu: Processor, stalled: bool) -> Result<Trace> {
    prepare(&mut cpu, stalled)?;
    finish(cpu, crate::firmware::routines::MAIN.address, stalled)
}

pub(super) fn prepare(cpu: &mut Processor, stalled: bool) -> Result<()> {
    peripheral_registers::install(cpu)?;
    let mut trace = Trace::default();
    trace.bus.stalled = stalled;
    cpu.get_data_mut().lcd = Some(Box::new(trace));
    for (start, end) in [
        (0x40021000, 0x400213ff),
        (0x50000000, 0x50001fff),
        (SPI, SPI + 0x3ff),
        (USB_CONTROL, USB_BCDR + 3),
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
    Ok(())
}

pub(super) fn finish(mut cpu: Processor, start: u64, stalled: bool) -> Result<Trace> {
    let outcome = startup_clock::run_startup(&mut cpu, start);
    if stalled {
        ensure!(
            cpu.get_data().lcd.as_ref().unwrap().attachment.is_none(),
            "USB attachment reached with a stalled display"
        );
    }
    outcome?;
    ensure!(
        read_word(&cpu, USB_BCDR)? & DPLUS_PULLUP != 0,
        "USB pull-up inactive at scheduler"
    );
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
            "usb_attachment":trace.attachment,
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

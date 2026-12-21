use super::{
    cortex_m::{ARGUMENTS, Processor, read_word},
    execution_trace::{MachineState, RoutineEntry},
};
use crate::{
    display::{PanelTransfer, WIDTH},
    firmware::routines::*,
};
use anyhow::{Result, ensure};
use unicorn_engine::{HookType, RegisterARM, Unicorn};

const GPIO_PORT_B_INPUT: u64 = 0x5000_0410;
const CHIP_SELECT: u32 = 0x80;
const DATA_MODE: u32 = 0x10;

pub(super) fn install(cpu: &mut Processor) -> Result<()> {
    cpu.add_mem_hook(
        HookType::MEM_INVALID,
        1,
        0,
        |cpu, access, address, size, _| {
            if access == unicorn_engine::MemType::READ_UNMAPPED {
                cpu.get_data_mut().unmapped_read = Some(address);
            }
            cpu.get_data_mut().stop_reason =
                Some(format!("{access:?} at 0x{address:08X} ({size} bytes)"));
            false
        },
    )?;
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        0x5000_0000,
        0x5000_1FFF,
        |cpu, _, address, _, value| {
            let result = mirror_output_pins(cpu, address, value as u32);
            stop_on_error(cpu, result);
            true
        },
    )?;
    for &routine in ROUTINES {
        cpu.add_code_hook(routine.address, routine.address, move |cpu, _, _| {
            let result = observe_entry(cpu, routine);
            stop_on_error(cpu, result);
        })?;
    }
    Ok(())
}

pub(super) fn stop_on_error(cpu: &mut Unicorn<MachineState>, result: Result<()>) {
    if let Err(error) = result {
        cpu.get_data_mut().stop_reason = Some(error.to_string());
        let _ = cpu.emu_stop();
    }
}

fn mirror_output_pins(cpu: &mut Unicorn<MachineState>, address: u64, value: u32) -> Result<()> {
    let port = address & !0x3ff;
    let pins = port + 0x10;
    let updated = match address - port {
        0x18 => (read_word(cpu, pins)? | (value & 0xffff)) & !(value >> 16),
        0x28 => read_word(cpu, pins)? & !value,
        _ => return Ok(()),
    };
    cpu.mem_write(pins, &updated.to_le_bytes())?;
    if address - port == 0x28 && cpu.get_data().panel.is_some() {
        super::panel_inputs::scan_selected_row(cpu, pins, value)?;
    }
    Ok(())
}

fn observe_entry(cpu: &mut Unicorn<MachineState>, routine: Routine) -> Result<()> {
    if cpu.get_data().panel.is_some()
        && matches!(
            routine,
            READ_GPIO
                | WRITE_GPIO
                | CHECK_OUTSIDE_CLIP
                | WRITE_PIXEL
                | DRAW_POINT
                | READ_GLYPH_METRICS
        )
    {
        return Ok(());
    }
    let calls = cpu
        .get_data_mut()
        .trace
        .calls
        .entry(routine.name)
        .or_default();
    *calls += 1;
    if *calls <= 3 {
        let mut arguments = [0; 4];
        for (value, register) in arguments.iter_mut().zip(ARGUMENTS) {
            *value = cpu.reg_read(register)? as u32;
        }
        let sample = RoutineEntry {
            routine: routine.name,
            program_counter: routine.address,
            link_register: cpu.reg_read(RegisterARM::LR)?,
            arguments,
        };
        cpu.get_data_mut().trace.samples.push(sample);
    }
    match routine {
        SAMPLE_MODEL_PINS => {
            // The firmware chooses 61 keys for PC2 high and PC3/PC5 low.
            let input = 0x5000_0810;
            let levels = (read_word(cpu, input)? & !0x2c) | 4;
            cpu.mem_write(input, &levels.to_le_bytes())?;
            return Ok(());
        }
        ENCODER_HISTORY_FULL => return super::encoder_history::record_full_table(cpu),
        SCAN_ENCODERS => {
            if let Some(panel) = &mut cpu.get_data_mut().panel {
                panel.encoders.advance();
            }
            return Ok(());
        }
        HANDLE_BUTTON_PRESS | HANDLE_BUTTON_RELEASE | HANDLE_ENCODER_TURN => {
            return super::panel_events::record(cpu, routine);
        }
        WRITE_SPI => {
            if cpu.get_data().lcd.is_some() {
                return super::lcd_trace::begin(cpu);
            }
            capture_panel_transfer(cpu)?;
        }
        DELAY => {
            let delay = cpu.reg_read(RegisterARM::R0)? as u32;
            if cpu.get_data().lcd.is_some() {
                // The detailed trace executes the guest loop and supplies SysTick separately.
                return Ok(());
            }
            if cpu.get_data().panel.is_none() {
                cpu.get_data_mut().trace.delay_arguments.push(delay);
            }
        }
        _ => return Ok(()),
    }
    let caller = cpu.reg_read(RegisterARM::LR)?;
    cpu.reg_write(RegisterARM::R0, 0)?;
    cpu.reg_write(RegisterARM::PC, caller)?;
    Ok(())
}

fn capture_panel_transfer(cpu: &mut Unicorn<MachineState>) -> Result<()> {
    let source = cpu.reg_read(RegisterARM::R1)?;
    let length = cpu.reg_read(RegisterARM::R2)? as usize;
    let pins = read_word(cpu, GPIO_PORT_B_INPUT)?;
    ensure!(
        pins & CHIP_SELECT == 0 && (1..=WIDTH).contains(&length),
        "Invalid LCD transfer"
    );
    let bytes = cpu.mem_read_as_vec(source, length)?;
    let transfer = if pins & DATA_MODE == 0 {
        PanelTransfer::Command(bytes)
    } else {
        PanelTransfer::Data(bytes)
    };
    cpu.get_data_mut().trace.transfers.push(transfer);
    Ok(())
}

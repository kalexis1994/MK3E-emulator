//! Synthetic ready bits let the original startup code progress without real peripherals.
use super::{
    cortex_m::{Processor, map_writable, read_word},
    execution_trace::{MachineState, RegisterAccess},
    hardware_hooks::stop_on_error,
};
use anyhow::Result;
use unicorn_engine::{HookType, MemType, RegisterARM, Unicorn};

const CLOCK_CONTROL: u64 = 0x4002_1000;
const CLOCK_CONFIGURATION: u64 = 0x4002_1008;
const ADC_STATUS: u64 = 0x4001_2400;
const ADC_CONTROL: u64 = 0x4001_2408;
const SERIAL_STATUS: [u64; 3] = [0x4001_381C, 0x4000_441C, 0x4000_481C];
const TIMER_STATUS: u64 = 0x4000_9400;

pub(super) fn install(cpu: &mut Processor) -> Result<()> {
    for region in [
        0x4000_0000..0x4000_8000,
        0x4000_9000..0x4000_A000,
        0x4001_0000..0x4001_1000,
        0x4001_2000..0x4001_5000,
        0x4002_0000..0x4002_3000,
        0x5000_1000..0x5000_2000,
    ] {
        map_writable(cpu, region)?;
    }
    for address in SERIAL_STATUS {
        cpu.mem_write(address, &0x0060_00C0_u32.to_le_bytes())?;
    }
    cpu.mem_write(TIMER_STATUS, &0x18_u32.to_le_bytes())?;
    cpu.add_mem_hook(
        HookType::MEM_READ | HookType::MEM_WRITE,
        0x4000_0000,
        0x5000_1FFF,
        |cpu, access, address, _, _| {
            let result = observe_register(cpu, access, address);
            stop_on_error(cpu, result);
            true
        },
    )?;
    Ok(())
}

fn observe_register(cpu: &mut Unicorn<MachineState>, access: MemType, address: u64) -> Result<()> {
    if cpu.get_data().panel.is_some()
        && !matches!(
            address,
            CLOCK_CONTROL | CLOCK_CONFIGURATION | ADC_STATUS | ADC_CONTROL
        )
    {
        return Ok(());
    }
    let program_counter = cpu.reg_read(RegisterARM::PC)?;
    let register = cpu
        .get_data_mut()
        .trace
        .register_accesses
        .entry(format!("0x{address:08X}"))
        .or_insert_with(|| RegisterAccess {
            first_program_counter: program_counter,
            ..Default::default()
        });
    if access == MemType::WRITE {
        register.writes += 1;
        return Ok(());
    }
    register.reads += 1;
    let updated = match address {
        CLOCK_CONTROL => acknowledge_clock_sources(read_word(cpu, address)?),
        CLOCK_CONFIGURATION => {
            let requested = read_word(cpu, address)?;
            (requested & !0x38) | ((requested & 7) << 3)
        }
        ADC_STATUS => read_word(cpu, address)? | 1,
        ADC_CONTROL => {
            let mut control = read_word(cpu, address)? & !(1 << 31);
            if control & 16 != 0 {
                control &= !20;
            }
            if control & 2 != 0 {
                control &= !3;
            }
            control
        }
        _ => return Ok(()),
    };
    if let Some(lcd) = cpu.get_data_mut().lcd.as_mut() {
        lcd.synthetic(address, updated);
    }
    cpu.mem_write(address, &updated.to_le_bytes())?;
    Ok(())
}

fn acknowledge_clock_sources(control: u32) -> u32 {
    let mut status = control;
    for (enable_bit, ready_bit) in [(8, 10), (16, 17), (22, 23), (24, 25)] {
        let enabled = (control >> enable_bit) & 1;
        status = (status & !(1 << ready_bit)) | (enabled << ready_bit);
    }
    status
}

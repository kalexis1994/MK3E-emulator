//! Non-executable virtual storage. Only the guest's saved data pages survive
//! a power cycle. The verified application stays mapped read-only.
use super::{
    cortex_m::{Processor, map_writable, read_word},
    execution_trace::MachineState,
    hardware_hooks::stop_on_error,
};
use crate::firmware::memory_layout::{FACTORY_INFORMATION_PAGE, FLASH_END, FLASH_PAGES};
use anyhow::{Result, ensure};
use unicorn_engine::{HookType, MemType, Prot, Unicorn};

const PAGE_BYTES: u64 = 2048;
const FLASH_BASE: u64 = 0x0800_0000;
const CAPACITY_KIB: u64 = 0x1fff_75e0;
const KEY_REGISTER: u64 = 0x4002_2008;
const STATUS: u64 = 0x4002_2010;
const CONTROL: u64 = 0x4002_2014;
const LOCK: u32 = 1 << 31;
const START: u32 = 1 << 16;
const ERASE_PAGE: u32 = 2;
const PROGRAM: u32 = 1;
const STORAGE_BYTES: usize = (FLASH_END - FLASH_PAGES.end) as usize;

pub(super) fn snapshot(cpu: &Processor) -> Result<Vec<u8>> {
    Ok(cpu.mem_read_as_vec(FLASH_PAGES.end, STORAGE_BYTES)?)
}

pub(super) fn install(
    cpu: &mut Processor,
    payload_end: u64,
    previous: Option<&[u8]>,
) -> Result<()> {
    map_writable(cpu, FLASH_PAGES.end..FLASH_END)?;
    cpu.mem_write(payload_end, &vec![0xff; (FLASH_END - payload_end) as usize])?;
    if let Some(data) = previous {
        ensure!(
            data.len() == STORAGE_BYTES,
            "Unexpected virtual storage size"
        );
        cpu.mem_write(FLASH_PAGES.end, data)?;
    }
    cpu.mem_map(FACTORY_INFORMATION_PAGE, 4096, Prot::READ)?;
    let capacity = ((FLASH_END - FLASH_BASE) / 1024) as u32;
    cpu.mem_write(CAPACITY_KIB, &capacity.to_le_bytes())?;
    cpu.mem_write(CONTROL, &LOCK.to_le_bytes())?;

    cpu.add_mem_hook(
        HookType::MEM_READ | HookType::MEM_WRITE,
        KEY_REGISTER,
        CONTROL,
        |cpu, access, address, _, value| {
            let result = access_register(cpu, access, address, value as u32);
            stop_on_error(cpu, result);
            true
        },
    )?;
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        FLASH_PAGES.end,
        FLASH_END - 1,
        |cpu, _, address, size, value| {
            let result = check_program_word(cpu, address, size, value as u32);
            stop_on_error(cpu, result);
            true
        },
    )?;
    Ok(())
}

fn access_register(
    cpu: &mut Unicorn<MachineState>,
    access: MemType,
    address: u64,
    value: u32,
) -> Result<()> {
    match (access, address) {
        // The guest clears flags by writing ones. Complete each virtual
        // operation synchronously, with no busy interval or error flags.
        (MemType::READ, STATUS) => cpu.mem_write(STATUS, &0u32.to_le_bytes())?,
        (MemType::READ, CONTROL) => {
            let ready = read_word(cpu, CONTROL)? & !START;
            cpu.mem_write(CONTROL, &ready.to_le_bytes())?;
        }
        (MemType::WRITE, KEY_REGISTER) => {
            if read_word(cpu, KEY_REGISTER)? == 0x4567_0123 && value == 0xcdef_89ab {
                let unlocked = read_word(cpu, CONTROL)? & !LOCK;
                cpu.mem_write(CONTROL, &unlocked.to_le_bytes())?;
            }
        }
        (MemType::WRITE, CONTROL) if value & START != 0 => {
            ensure!(
                read_word(cpu, CONTROL)? & LOCK == 0 && value & 7 == ERASE_PAGE,
                "Unexpected virtual flash operation"
            );
            let page = u64::from((value >> 3) & 127);
            let target = FLASH_BASE + page * PAGE_BYTES;
            ensure!(
                target >= FLASH_PAGES.end && target + PAGE_BYTES <= FLASH_END,
                "Page outside virtual data storage"
            );
            cpu.mem_write(target, &[0xff; PAGE_BYTES as usize])?;
            let pages = &mut cpu.get_data_mut().erased_pages;
            if pages.len() == 128 {
                pages.pop_front();
            }
            pages.push_back(target as u32);
        }
        _ => {}
    }
    Ok(())
}

fn check_program_word(
    cpu: &Unicorn<MachineState>,
    address: u64,
    size: usize,
    value: u32,
) -> Result<()> {
    let control = read_word(cpu, CONTROL)?;
    ensure!(
        control & (LOCK | PROGRAM | ERASE_PAGE) == PROGRAM
            && size == 4
            && address.is_multiple_of(4),
        "Unexpected write to virtual data storage"
    );
    ensure!(
        read_word(cpu, address)? & value == value,
        "Virtual flash requires erase before programming"
    );
    Ok(())
}

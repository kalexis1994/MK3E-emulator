//! Exercise only the application handoff. No peripheral hooks or virtual mailbox.
use crate::firmware::{
    memory_layout::{APPLICATION_START, FLASH_PAGES, SRAM, VECTOR_TABLE_REGISTER},
    package_audit::startup::{VECTOR_COUNT, inspect_vectors},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use unicorn_engine::{Arch, ArmCpuModel, Mode, Prot, RegisterARM, Unicorn};

const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/startup-probe.bin"));
const RUST_ENTRY: u64 = APPLICATION_START + VECTOR_COUNT as u64 * 4;
const SYSTEM_PAGE: u64 = 0xe000_e000;
const INITIAL_DATA: [u8; 8] = [0x78, 0x56, 0x34, 0x12, 0xef, 0xcd, 0xab, 0x90];
const BSS_BYTES: usize = 32;
const USE_PROCESS_STACK: u64 = 1 << 1;

pub(super) fn verify(reference: &[u8]) -> Result<Value> {
    let vectors = inspect_vectors(PROBE, reference)?;
    ensure!(
        vectors.stack == SRAM.end && vectors.end <= FLASH_PAGES.end,
        "Invalid startup bounds"
    );
    ensure!(
        vectors.incompatible_slots.is_empty(),
        "Unexpected vector slots {:?}",
        vectors.incompatible_slots
    );
    for fill in [0xa5, 0x5a] {
        for control in [0, USE_PROCESS_STACK] {
            execute_reset(PROBE, vectors.reset, fill, control)?;
        }
    }
    Ok(json!({
        "bytes": PROBE.len(),
        "vector_words_checked": VECTOR_COUNT,
        "stack": format!("0x{:08X}", vectors.stack),
        "reset": format!("0x{:08X}", vectors.reset),
        "rust_entry": format!("0x{RUST_ENTRY:08X}"),
        "vtor": format!("0x{APPLICATION_START:08X}"),
        "interrupts_masked": true,
        "data_bytes_verified": INITIAL_DATA.len(),
        "bss_bytes_verified": BSS_BYTES,
        "remaining_sram_unchanged": true,
        "initial_stack_modes": ["MSP", "PSP"],
        "ram_patterns": ["0xA5", "0x5A"]
    }))
}

fn execute_reset(payload: &[u8], reset: u64, fill: u8, initial_control: u64) -> Result<()> {
    let mut cpu = Unicorn::new(Arch::ARM, Mode::MCLASS | Mode::THUMB)?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    cpu.mem_map(
        FLASH_PAGES.start,
        FLASH_PAGES.end - FLASH_PAGES.start,
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, payload)?;
    let writable = Prot::READ | Prot::WRITE;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, writable)?;
    cpu.mem_map(SYSTEM_PAGE, 4096, writable)?;

    // The handoff starts with a stale, aligned stack and a dirty RAM image.
    let mut ram = vec![fill; (SRAM.end - SRAM.start) as usize];
    cpu.mem_write(SRAM.start, &ram)?;
    cpu.reg_write(RegisterARM::MSP, SRAM.end - 256)?;
    cpu.reg_write(RegisterARM::PSP, SRAM.end - 512)?;
    cpu.reg_write(RegisterARM::CONTROL, initial_control)?;
    let initial_sp = if initial_control == 0 {
        SRAM.end - 256
    } else {
        SRAM.end - 512
    };
    ensure!(
        cpu.reg_read(RegisterARM::SP)? == initial_sp,
        "Initial stack selection failed"
    );
    cpu.reg_write(RegisterARM::PRIMASK, 0)?;
    cpu.emu_start(reset, RUST_ENTRY, 500_000, 10_000)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == RUST_ENTRY,
        "Reset missed Rust entry"
    );
    ensure!(
        cpu.reg_read(RegisterARM::CONTROL)? == 0 && cpu.reg_read(RegisterARM::SP)? == SRAM.end,
        "Reset did not reload MSP"
    );
    ensure!(
        cpu.reg_read(RegisterARM::PRIMASK)? == 1,
        "Interrupts enabled during startup"
    );

    let mut system = [0u8; 4096];
    let vtor = (VECTOR_TABLE_REGISTER - SYSTEM_PAGE) as usize;
    system[vtor..vtor + 4].copy_from_slice(&(APPLICATION_START as u32).to_le_bytes());
    ensure!(
        cpu.mem_read_as_vec(SYSTEM_PAGE, system.len())? == system,
        "Unexpected system page or VTOR"
    );
    let data_end = 4 + INITIAL_DATA.len();
    ram[4..data_end].copy_from_slice(&INITIAL_DATA);
    ram[data_end..data_end + BSS_BYTES].fill(0);
    ensure!(
        cpu.mem_read_as_vec(SRAM.start, ram.len())? == ram,
        "RAM initialization or guard mismatch"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_reaches_rust_without_the_virtual_board() -> Result<()> {
        verify(PROBE)?;
        Ok(())
    }

    #[test]
    fn altered_flash_initializer_is_detected() {
        let mut broken = PROBE.to_vec();
        let reset = inspect_vectors(PROBE, PROBE).unwrap().reset;
        let offset = broken
            .windows(INITIAL_DATA.len())
            .position(|bytes| bytes == INITIAL_DATA)
            .unwrap();
        broken[offset] ^= 1;
        let error = execute_reset(&broken, reset, 0xa5, 0).unwrap_err();
        assert!(error.to_string().contains("RAM initialization"));
    }
}

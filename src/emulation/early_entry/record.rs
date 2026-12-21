//! Require fresh execution evidence even if all SRAM bytes already match.
use super::*;
use machine::{Cpu, MAIN_STACK, PROCESS_STACK};

const START: u32 = u32::from_le_bytes(*b"RF06");
const DONE: u32 = u32::from_le_bytes(*b"DONE");
pub(super) const SIZE: usize = 32;

fn words(state: Handoff) -> [u32; 8] {
    let active = if state.control == 0 {
        MAIN_STACK
    } else {
        PROCESS_STACK
    };
    [
        START,
        state.mask,
        state.control,
        0,
        MAIN_STACK as u32,
        PROCESS_STACK as u32,
        active as u32,
        DONE,
    ]
}

pub(super) fn bytes(state: Handoff) -> Vec<u8> {
    words(state)
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

pub(super) fn classify(cpu: &Cpu, state: Handoff) -> Result<&'static str> {
    let trace = cpu.get_data();
    if trace.instructions.first() != Some(&RESET) || cpu.reg_read(RegisterARM::R6)? != 6 {
        return Ok("unobserved");
    }
    let invalidation = (ENTRY_RECORD + 28, 4, 0);
    if !trace
        .writes
        .starts_with(&[invalidation, (ENTRY_RECORD, 4, START)])
    {
        return Ok("first_instruction");
    }
    let stores = words(state)
        .into_iter()
        .enumerate()
        .map(|(index, value)| (ENTRY_RECORD + 4 * index as u64, 4, value));
    if trace.writes[1..].iter().copied().eq(stores)
        && cpu.reg_read(RegisterARM::PC)? == ENTRY_COMMITTED
        && cpu.mem_read_as_vec(ENTRY_RECORD, SIZE)? == bytes(state)
    {
        return Ok("committed");
    }
    Ok("record_started")
}

pub(super) fn verify(cpu: &Cpu, state: Handoff) -> Result<()> {
    ensure!(
        classify(cpu, state)? == "committed",
        "Missing ordered RF 06 stores"
    );
    let trace = cpu.get_data();
    let image_end = APPLICATION_START + PROBE.len() as u64;
    ensure!(
        trace.instructions.starts_with(&[RESET, FIRST_STEP])
            && trace.instructions.contains(&RECORD_STARTED)
            && trace
                .instructions
                .iter()
                .all(|pc| (RESET..ENTRY_COMMITTED).contains(pc)),
        "Unexpected reset path"
    );
    ensure!(
        trace.blocked_write.is_none()
            && trace
                .reads
                .iter()
                .all(|&(address, width)| address >= APPLICATION_START
                    && address + width as u64 <= image_end),
        "Unexpected memory access"
    );
    let mut ram = vec![state.fill; (SRAM.end - SRAM.start) as usize];
    let offset = (ENTRY_RECORD - SRAM.start) as usize;
    ram[offset..offset + SIZE].copy_from_slice(&bytes(state));
    ensure!(
        cpu.mem_read_as_vec(SRAM.start, ram.len())? == ram,
        "SRAM guard mismatch"
    );
    ensure!(
        cpu.reg_read(RegisterARM::MSP)? == MAIN_STACK
            && cpu.reg_read(RegisterARM::PSP)? == PROCESS_STACK
            && cpu.reg_read(RegisterARM::CONTROL)? == u64::from(state.control)
            && cpu.reg_read(RegisterARM::PRIMASK)? == 1,
        "Unexpected core state"
    );
    Ok(())
}

pub(super) fn snapshot(cpu: &Cpu, fill: u8) -> Result<Value> {
    let data = cpu.mem_read_as_vec(ENTRY_RECORD, SIZE)?;
    let word =
        |index: usize| u32::from_le_bytes(data[index * 4..index * 4 + 4].try_into().unwrap());
    Ok(json!({
        "ram_fill": fill, "r6": cpu.reg_read(RegisterARM::R6)?,
        "primask": word(1), "control": word(2), "ipsr": word(3),
        "msp": hex(word(4).into()), "psp": hex(word(5).into()), "sp": hex(word(6).into())
    }))
}

pub(super) fn trace(cpu: &Cpu) -> Value {
    let trace = cpu.get_data();
    json!({
        "instruction_pcs": trace.instructions.iter().copied().map(hex).collect::<Vec<_>>(),
        "data_reads": trace.reads.iter().map(|&(address, width)| json!({"address":hex(address),"width":width})).collect::<Vec<_>>(),
        "writes": trace.writes.iter().map(|&(address, width, value)| json!({"address":hex(address),"width":width,"value":hex(value.into())})).collect::<Vec<_>>()
    })
}

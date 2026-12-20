//! Read the guest's allocation failure at the return-zero branch.
//! The lab never removes or replaces a slot for the firmware.
use super::{cortex_m::read_word, execution_trace::MachineState};
use crate::firmware::memory_layout::{ENCODER_HISTORY, TICK_COUNTER};
use anyhow::Result;
use serde::Serialize;
use unicorn_engine::{RegisterARM, Unicorn};

#[derive(Debug, Serialize)]
pub struct EncoderRejection {
    pub scan: u32,
    pub control_id: u16,
    pub occupied: [EncoderSlot; 9],
}

#[derive(Debug, Default, Copy, Clone, Serialize)]
pub struct EncoderSlot {
    pub control_id: u16,
    pub inactive_ms: u32,
}

pub(super) fn record_full_table(cpu: &mut Unicorn<MachineState>) -> Result<()> {
    let table = cpu.reg_read(RegisterARM::R4)?;
    if table != ENCODER_HISTORY {
        return Ok(());
    }
    let control_id = read_word(cpu, cpu.reg_read(RegisterARM::SP)?)? as u16;
    let now = read_word(cpu, TICK_COUNTER)?;
    let mut occupied = [EncoderSlot::default(); 9];
    for (index, slot) in occupied.iter_mut().enumerate() {
        let row = table + 4 + 20 * index as u64;
        slot.control_id = read_word(cpu, row)? as u16;
        slot.inactive_ms = now.wrapping_sub(read_word(cpu, row + 8)?);
    }
    let state = cpu.get_data_mut();
    if state.encoder_rejections.len() == 256 {
        state.encoder_rejections.pop_front();
    }
    state.encoder_rejections.push_back(EncoderRejection {
        scan: state.trace.synthetic_ticks,
        control_id,
        occupied,
    });
    Ok(())
}

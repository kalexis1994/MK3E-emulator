//! Offline DMA sink for serial MIDI. Only the guest advances its send queue.
use super::cortex_m::{Processor, invoke, read_word};
use crate::firmware::{memory_layout::SRAM, routines::SERVICE_MIDI_TX};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::VecDeque;
use unicorn_engine::HookType;

const DMA_STATUS: u64 = 0x4002_0000;
const CHANNEL_CONTROL: u64 = DMA_STATUS + 0x1C;
const TRANSFER_COMPLETE: u32 = 0x20;
const USART_TX: u32 = 0x4001_3828;

#[derive(Debug, Serialize)]
pub struct SerialTransfer {
    pub scan: u32,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct SerialOutput {
    pub pending: bool,
    pub recent: VecDeque<SerialTransfer>,
}

pub(super) fn connect(cpu: &mut Processor) -> Result<()> {
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        CHANNEL_CONTROL,
        CHANNEL_CONTROL,
        |cpu, _, _, _, value| {
            cpu.get_data_mut().serial.pending = value & 1 != 0;
            true
        },
    )?;
    Ok(())
}

pub(super) fn finish_pending(cpu: &mut Processor) -> Result<()> {
    // An interrupt can immediately start a second block of queued bytes.
    for _ in 0..8 {
        if !cpu.get_data().serial.pending {
            return Ok(());
        }
        let length = (read_word(cpu, CHANNEL_CONTROL + 4)? & 0xffff) as usize;
        let destination = read_word(cpu, CHANNEL_CONTROL + 8)?;
        let source = u64::from(read_word(cpu, CHANNEL_CONTROL + 12)?);
        ensure!(
            destination == USART_TX
                && SRAM.contains(&source)
                && (1..=255).contains(&length)
                && source + length as u64 <= SRAM.end,
            "Unexpected serial DMA transfer"
        );
        let bytes = cpu.mem_read_as_vec(source, length)?;
        let scan = cpu.get_data().trace.synthetic_ticks;
        let output = &mut cpu.get_data_mut().serial;
        output.pending = false;
        if output.recent.len() == 1024 {
            output.recent.pop_front();
        }
        output.recent.push_back(SerialTransfer { scan, bytes });

        cpu.mem_write(CHANNEL_CONTROL + 4, &0_u32.to_le_bytes())?;
        let flags = read_word(cpu, DMA_STATUS)?;
        cpu.mem_write(DMA_STATUS, &(flags | TRANSFER_COMPLETE).to_le_bytes())?;
        let context = cpu.context_init()?;
        let serviced = invoke(cpu, SERVICE_MIDI_TX, &[]);
        cpu.context_restore(&context)?;
        cpu.mem_write(DMA_STATUS, &(flags & !TRANSFER_COMPLETE).to_le_bytes())?;
        serviced?;
    }
    anyhow::bail!("Serial DMA did not settle")
}

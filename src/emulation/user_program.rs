//! Build an offline program from the guest's Arturia defaults. The running
//! firmware prepares the record and writes its own paired storage page.
use super::cortex_m::{Processor, invoke, read_word};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

const RECORD_BYTES: usize = 0x3f8;
const SCRATCH: u32 = 0x2001_0000;
const NAME_OFFSET: usize = 8;
const NAME_BYTES: usize = 18;
const PARAMETERS_OFFSET: usize = 28;
const ENCODER_CC: usize = 13;
const FIRST_KNOB_CC: usize = 59;
const FIRST_FADER_CC: usize = 249;
const FIRST_PAD_CHANNEL: usize = 301;
const FIRST_PAD_NOTE: usize = 429;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserProgram {
    pub slot: u8,
    pub name: String,
    pub encoder_cc: Option<u8>,
    pub knob_cc: Option<[u8; 9]>,
    pub fader_cc: Option<[u8; 9]>,
    pub pad_channel: Option<u8>,
    pub pad_notes: Option<[u8; 16]>,
}

pub(super) fn program_number(slot: u8) -> Result<u8> {
    ensure!((1..=6).contains(&slot), "Expected user slot 1 through 6");
    Ok(slot + 1)
}

impl UserProgram {
    fn apply(&self, record: &mut [u8]) -> Result<()> {
        record[0] = program_number(self.slot)?;
        let name = self.name.as_bytes();
        ensure!(
            !name.is_empty()
                && name.len() < NAME_BYTES
                && name.iter().all(|b| (32..=126).contains(b)),
            "Expected 1 through 17 printable ASCII characters"
        );
        let label = &mut record[NAME_OFFSET..NAME_OFFSET + NAME_BYTES];
        label.fill(0);
        label[..name.len()].copy_from_slice(name);

        if let Some(cc) = self.encoder_cc {
            set_parameters(record, ENCODER_CC, &[cc], 127)?;
        }
        if let Some(knobs) = self.knob_cc {
            set_parameters(record, FIRST_KNOB_CC, &knobs, 127)?;
        }
        if let Some(faders) = self.fader_cc {
            set_parameters(record, FIRST_FADER_CC, &faders, 127)?;
        }
        if let Some(channel) = self.pad_channel {
            ensure!(channel > 0, "Expected pad channel 1 through 16");
            set_parameters(record, FIRST_PAD_CHANNEL, &[channel; 16], 16)?;
        }
        if let Some(notes) = self.pad_notes {
            set_parameters(record, FIRST_PAD_NOTE, &notes, 127)?;
        }
        Ok(())
    }
}

fn set_parameters(record: &mut [u8], first: usize, values: &[u8], maximum: u8) -> Result<()> {
    for (offset, &value) in values.iter().enumerate() {
        ensure!(
            value <= maximum,
            "Parameter {} exceeds {maximum}",
            first + offset
        );
        let normalized = (u32::from(value) * 32767 / u32::from(maximum)) as u16;
        let start = PARAMETERS_OFFSET + 2 * (first + offset);
        record[start..start + 2].copy_from_slice(&normalized.to_le_bytes());
    }
    Ok(())
}

pub(super) fn store(cpu: &mut Processor, program: &UserProgram) -> Result<()> {
    let index = program_number(program.slot)? - 2;
    let destination = read_word(cpu, USER_PROGRAM_ADDRESSES + 4 * u64::from(index))?;
    ensure!(
        USER_PROGRAM_STORAGE.contains(&u64::from(destination)) && destination.is_multiple_of(1024),
        "Unexpected user program address"
    );
    let context = cpu.context_init()?;
    let scratch = u64::from(SCRATCH);
    let previous = cpu.mem_read_as_vec(scratch, RECORD_BYTES)?;
    let result = (|| {
        invoke(cpu, LOAD_BUILT_IN_PROGRAM, &[SCRATCH, 0])?;
        let mut record = cpu.mem_read_as_vec(scratch, RECORD_BYTES)?;
        program.apply(&mut record)?;
        cpu.mem_write(scratch, &record)?;
        invoke(cpu, PREPARE_PROGRAM_RECORD, &[SCRATCH, SCRATCH])?;
        let prepared = cpu.mem_read_as_vec(scratch, RECORD_BYTES)?;
        invoke(
            cpu,
            SAVE_SETTINGS,
            &[
                SETTINGS_STORAGE_CONTEXT,
                SCRATCH,
                RECORD_BYTES as u32,
                destination,
            ],
        )?;
        ensure!(
            cpu.mem_read_as_vec(u64::from(destination), RECORD_BYTES)? == prepared,
            "User program readback failed"
        );
        Ok(())
    })();
    cpu.context_restore(&context)?;
    cpu.mem_write(scratch, &previous)?;
    result
}

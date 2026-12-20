//! Feed the firmware's ADC DMA buffer, then let its completion and timer
//! callbacks select the next bank, filter samples and emit control events.
use super::cortex_m::{Processor, invoke, read_word};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

const DMA_STATUS: u64 = 0x4002_0000;
const PAD_TIMER: u64 = 0x4001_4824;
const PAD_CHANNELS: [usize; 8] = [0, 1, 2, 3, 7, 6, 5, 4];
const SETTLING_SCANS: u32 = 64;
pub const INITIAL_FADERS: [u16; 9] = [287, 3563, 287, 3030, 2088, 573, 3153, 287, 3153];

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalogControl {
    Fader(u8),
    Pad(u8),
    Pitch,
    Modulation,
    Sustain,
}

pub(super) struct AnalogInputs {
    banks: [[u16; 11]; 2],
    remaining: u32,
    counter: u16,
}

impl Default for AnalogInputs {
    fn default() -> Self {
        let mut banks = [[0; 11]; 2];
        for (index, level) in INITIAL_FADERS.into_iter().enumerate() {
            banks[1][8 - index] = level;
        }
        banks[1][9] = 2048;
        Self {
            banks,
            remaining: SETTLING_SCANS,
            counter: 0,
        }
    }
}

impl AnalogInputs {
    pub fn set(&mut self, control: AnalogControl, value: u16) -> Result<()> {
        ensure!(value <= 4095, "ADC input must be 0 through 4095");
        let (bank, channel) = match control {
            AnalogControl::Fader(number @ 1..=9) => (1, 9 - number as usize),
            AnalogControl::Pad(number @ 1..=8) => (0, PAD_CHANNELS[number as usize - 1]),
            AnalogControl::Pitch => (1, 9),
            AnalogControl::Modulation => (0, 10),
            AnalogControl::Sustain => (0, 8),
            _ => anyhow::bail!("Invalid analog control {control:?}"),
        };
        if self.banks[bank][channel] != value {
            self.banks[bank][channel] = value;
            self.remaining = SETTLING_SCANS;
        }
        Ok(())
    }

    pub fn active(&self) -> bool {
        self.remaining > 0
    }

    pub fn sample(&mut self, cpu: &mut Processor) -> Result<()> {
        let saved = cpu.context_init()?;
        let result = self.sample_banks(cpu);
        cpu.context_restore(&saved)?;
        self.remaining = self.remaining.saturating_sub(1);
        result
    }

    fn sample_banks(&mut self, cpu: &mut Processor) -> Result<()> {
        for _ in 0..4 {
            ensure!(
                read_word(cpu, DMA_STATUS + 0x14)? == ADC_SAMPLES as u32
                    && read_word(cpu, DMA_STATUS + 0x0c)? == 11,
                "ADC DMA configuration changed"
            );
            let bank = ((read_word(cpu, ANALOG_MATRIX + 24)? >> 8) & 1) as usize;
            let mut samples = [0; 22];
            for (bytes, value) in samples.chunks_exact_mut(2).zip(self.banks[bank]) {
                bytes.copy_from_slice(&value.to_le_bytes());
            }
            cpu.mem_write(ADC_SAMPLES, &samples)?;
            self.counter = self.counter.wrapping_add(2500);
            cpu.mem_write(PAD_TIMER, &u32::from(self.counter).to_le_bytes())?;
            let flags = read_word(cpu, DMA_STATUS)?;
            cpu.mem_write(DMA_STATUS, &(flags | 2).to_le_bytes())?;
            invoke(cpu, ADC_DMA_INTERRUPT, &[])?;
            cpu.mem_write(DMA_STATUS, &flags.to_le_bytes())?;
            invoke(cpu, CONSUME_ADC_BANK, &[ADC_TIMER_HANDLE])?;
            invoke(cpu, SELECT_ADC_BANK, &[ADC_TIMER_HANDLE])?;
            ensure!(
                ((read_word(cpu, ANALOG_MATRIX + 24)? >> 8) & 1) as usize != bank,
                "ADC bank did not alternate"
            );
        }
        Ok(())
    }
}

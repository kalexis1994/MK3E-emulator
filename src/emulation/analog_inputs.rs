//! Feed the firmware's ADC DMA buffer, then let its completion and timer
//! callbacks select the next bank, filter samples and emit control events.
use super::cortex_m::{Processor, invoke, read_word};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

const DMA_STATUS: u64 = 0x4002_0000;
// The guest configures a 64 MHz timer with PSC=1000 and ARR=31.
// Round 500.5 us to half a millisecond, alternating the two banks.
const SAMPLE_MICROSECONDS: u16 = 500;
const BANKS_PER_SCAN: u32 = super::SCAN_INTERVAL_MS * 1000 / SAMPLE_MICROSECONDS as u32;
const PAD_CHANNELS: [usize; 8] = [0, 1, 2, 3, 7, 6, 5, 4];
const SETTLING_SCANS: u32 = 16;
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

    fn active(&self) -> bool {
        self.remaining > 0 || self.banks[0][..8].iter().any(|pressure| *pressure != 0)
    }

    pub fn advance_scan(&mut self, cpu: &mut Processor) -> Result<()> {
        if !self.active() {
            // The USB clock estimator observes this same time source.
            let saved = cpu.context_init()?;
            let result = self.advance_time(cpu, (super::SCAN_INTERVAL_MS * 1000) as u16);
            cpu.context_restore(&saved)?;
            return result;
        }
        let saved = cpu.context_init()?;
        let result = self.sample_banks(cpu);
        cpu.context_restore(&saved)?;
        self.remaining = self.remaining.saturating_sub(1);
        result
    }

    fn advance_time(&mut self, cpu: &mut Processor, microseconds: u16) -> Result<()> {
        let (counter, overflow) = self.counter.overflowing_add(microseconds);
        self.counter = counter;
        cpu.mem_write(PAD_TIMER_COUNT, &u32::from(counter).to_le_bytes())?;
        if overflow {
            invoke(cpu, HANDLE_TIMER_PERIOD, &[PAD_TIMER_HANDLE])?;
        }
        Ok(())
    }

    fn sample_banks(&mut self, cpu: &mut Processor) -> Result<()> {
        for _ in 0..BANKS_PER_SCAN {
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
            self.advance_time(cpu, SAMPLE_MICROSECONDS)?;
            let flags = read_word(cpu, DMA_STATUS)?;
            cpu.mem_write(DMA_STATUS, &(flags | 2).to_le_bytes())?;
            invoke(cpu, ADC_DMA_INTERRUPT, &[])?;
            cpu.mem_write(DMA_STATUS, &flags.to_le_bytes())?;
            invoke(cpu, HANDLE_TIMER_PERIOD, &[ADC_TIMER_HANDLE])?;
            invoke(cpu, SELECT_ADC_BANK, &[ADC_TIMER_HANDLE])?;
            ensure!(
                ((read_word(cpu, ANALOG_MATRIX + 24)? >> 8) & 1) as usize != bank,
                "ADC bank did not alternate"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn verify_pad_adc_routing() -> Result<()> {
    use crate::firmware::{ApplicationImage, DEFAULT_PACKAGE};
    let image = ApplicationImage::open(std::path::Path::new(DEFAULT_PACKAGE))?;
    let mut cpu = super::board::initialize_board(&image)?;
    // PB0..2 supply channels 8..10. PC7..10 are the two encoder pairs.
    assert_eq!(read_word(&cpu, 0x5000_0400)? & 0x3f, 0x3f);
    assert_eq!(read_word(&cpu, 0x5000_080c)? & 0x003f_c000, 0x0015_4000);
    assert_eq!(read_word(&cpu, 0x4001_2428)?, 0x7ff);
    assert_eq!(read_word(&cpu, 0x5000_0000)? & 0xffff, 0xffff);
    assert_eq!(read_word(&cpu, ANALOG_MATRIX + 16)?, 0x5000_0400);
    assert_eq!(read_word(&cpu, ANALOG_MATRIX + 20)?, 1 << 10);
    let writes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let observed = writes.clone();
    cpu.add_mem_hook(
        unicorn_engine::HookType::MEM_WRITE,
        0x5000_0418,
        0x5000_0428,
        move |_, _, addr, _, value| {
            observed.borrow_mut().push((addr, value));
            true
        },
    )?;
    for bank in [1, 0] {
        cpu.mem_write(DMA_STATUS, &2u32.to_le_bytes())?;
        invoke(&mut cpu, ADC_DMA_INTERRUPT, &[])?;
        cpu.mem_write(DMA_STATUS, &0u32.to_le_bytes())?;
        invoke(&mut cpu, HANDLE_TIMER_PERIOD, &[ADC_TIMER_HANDLE])?;
        invoke(&mut cpu, SELECT_ADC_BANK, &[ADC_TIMER_HANDLE])?;
        assert_eq!((read_word(&cpu, ANALOG_MATRIX + 24)? >> 8) & 1, bank);
    }
    assert_eq!(*writes.borrow(), [(0x5000_0418, 1024), (0x5000_0428, 1024)]);
    Ok(())
}

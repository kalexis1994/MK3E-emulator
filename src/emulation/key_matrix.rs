//! Two active-low contacts per key. The firmware decodes the wiring, measures
//! the interval, applies the velocity curve and selects the outgoing note.
use super::cortex_m::{Processor, invoke, read_word};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};

const ROWS: [usize; 8] = [4, 2, 0, 12, 10, 8, 6, 14];
const COLUMNS: [u16; 8] = [8, 6, 5, 4, 3, 2, 1, 0];
const CONTACT_MASK: u32 = 0x017f;
const PORT_D_INPUT: u64 = 0x5000_0c10;

pub(super) struct KeyMatrix {
    rows: [u16; 16],
}

impl KeyMatrix {
    pub fn connect(cpu: &Processor) -> Result<Self> {
        ensure!(
            read_word(cpu, KEY_SCANNER + 0x18)? == 0x0008_083D
                && read_word(cpu, KEY_SCANNER + 0x20)? & 0xff == 16
                && read_word(cpu, KEY_SCANNER + 0x3A0)? == (DECODE_61_KEYS.address as u32 | 1),
            "Expected the 61-key scanner with 16 contact rows"
        );
        Ok(Self {
            rows: [u16::MAX; 16],
        })
    }

    pub fn set_contact(
        &mut self,
        cpu: &mut Processor,
        key: u8,
        down: bool,
        travel_ticks: u16,
    ) -> Result<()> {
        ensure!(key < 61, "Key index must be 0 through 60");
        let row = ROWS[key as usize / 8];
        let mask = 1 << COLUMNS[key as usize % 8];
        if (self.rows[row] & mask == 0) == down {
            return Ok(());
        }
        let context = cpu.context_init()?;
        let inputs = read_word(cpu, PORT_D_INPUT)?;
        let result = (|| {
            if down {
                self.rows[row] &= !mask;
                self.scan(cpu, inputs)?;
                let time = read_word(cpu, PERFORMANCE_TIMER)?.wrapping_add(u32::from(travel_ticks));
                cpu.mem_write(PERFORMANCE_TIMER, &time.to_le_bytes())?;
                self.rows[row + 1] &= !mask;
            } else {
                self.rows[row + 1] |= mask;
                self.scan(cpu, inputs)?;
                self.rows[row] |= mask;
            }
            self.scan(cpu, inputs)
        })();
        cpu.context_restore(&context)?;
        cpu.mem_write(PORT_D_INPUT, &inputs.to_le_bytes())?;
        result
    }

    fn scan(&mut self, cpu: &mut Processor, inputs: u32) -> Result<()> {
        for row in self.rows {
            let levels = (inputs & !CONTACT_MASK) | (u32::from(row) & CONTACT_MASK);
            cpu.mem_write(PORT_D_INPUT, &levels.to_le_bytes())?;
            invoke(cpu, SAMPLE_KEY_ROW, &[KEY_SCANNER as u32])?;
        }
        Ok(())
    }
}

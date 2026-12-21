//! Reassemble the serial stream from port writes, independently of the guest.
use super::*;

const CLOCK: u32 = 1 << 3;
const MOSI: u32 = 1 << 5;
const OUTPUTS: u32 = CLOCK | MOSI | DC | RESET | CS;

#[derive(Default)]
pub(super) struct Pins {
    pub bus: Bus,
    pub error: Option<String>,
    levels: u32,
    shift: u8,
    pub edges: usize,
}

impl Pins {
    pub fn drive(&mut self, value: u32) -> Result<()> {
        let high = value & 0xffff;
        let low = value >> 16;
        ensure!(
            (high | low) & !OUTPUTS == 0 && high & low == 0,
            "Invalid display pins"
        );
        let previous = self.levels;
        self.levels = (previous | high) & !low;
        let change = previous ^ self.levels;
        if previous & CS == 0 && previous & RESET != 0 {
            ensure!(change & (RESET | DC) == 0, "Mode changed during transfer");
        }
        if change & CS != 0 {
            ensure!(
                self.levels & CLOCK != 0 && self.edges.is_multiple_of(8),
                "Select changed outside byte boundary"
            );
        }
        self.bus.write(SET, 4, value)?;
        if self.levels & CS == 0 {
            ensure!(self.levels & RESET != 0, "Selected during reset");
            if change & CLOCK != 0 && self.levels & CLOCK != 0 {
                ensure!(change & MOSI == 0, "Unstable data on sampling edge");
                self.shift = (self.shift << 1) | u8::from(self.levels & MOSI != 0);
                self.edges += 1;
                if self.edges.is_multiple_of(8) {
                    self.bus.write(DATA, 1, u32::from(self.shift))?;
                    self.bus.status()?;
                }
            }
        }
        Ok(())
    }
}

#[test]
fn reject_unrelated_pins_and_partial_serial_bytes() -> Result<()> {
    let mut pins = Pins::default();
    assert!(pins.drive(1 << 8).is_err());
    pins.drive(CLOCK | CS | RESET)?;
    pins.drive(CS << 16)?;
    pins.drive(CLOCK << 16)?;
    pins.drive(CLOCK)?;
    assert!(pins.drive(CS).is_err());
    Ok(())
}

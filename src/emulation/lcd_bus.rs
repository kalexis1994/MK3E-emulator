//! Minimal transmit-side model. No timing or electrical claims.
use crate::display::{PanelTransfer, WIDTH};
use anyhow::{Result, bail, ensure};

pub(super) const SPI: u64 = 0x4001_3000;
pub(super) const STATUS: u64 = SPI + 8;
pub(super) const DATA: u64 = SPI + 12;
pub(super) const GPIO: u64 = 0x5000_0400;
pub(super) const SET: u64 = GPIO + 0x18;
pub(super) const CLEAR: u64 = GPIO + 0x28;
pub(super) const RESET: u32 = 1 << 6;
pub(super) const CS: u32 = 1 << 7;
pub(super) const DC: u32 = 1 << 4;

#[derive(Default)]
pub(super) struct Bus {
    pub(super) pins: u32,
    bytes: Vec<u8>,
    busy: bool,
    pub stalled: bool,
    #[cfg(test)]
    pub allow_column_spans: bool,
    pub transfers: Vec<PanelTransfer>,
    pub reset: Vec<bool>,
    pub polls: usize,
}

impl Bus {
    // One busy sample per write, followed by TXE. No receiver is modeled.
    pub fn status(&mut self) -> Result<u32> {
        self.polls += 1;
        ensure!(self.polls <= 16_384, "SPI status budget exhausted");
        if self.stalled || std::mem::take(&mut self.busy) {
            Ok(0x80)
        } else {
            Ok(2)
        }
    }

    pub fn write(&mut self, address: u64, width: usize, value: u32) -> Result<()> {
        match address {
            DATA => {
                ensure!(
                    width == 1 && self.pins & (CS | RESET) == RESET,
                    "Invalid SPI data write"
                );
                ensure!(
                    !self.busy && self.bytes.len() < WIDTH,
                    "SPI FIFO or transfer overrun"
                );
                self.bytes.push(value as u8);
                self.busy = true;
            }
            SET | CLEAR => {
                ensure!(width == 4, "Unexpected GPIO write width");
                let old = self.pins;
                self.pins = if address == SET {
                    (old | (value & 0xffff)) & !(value >> 16)
                } else {
                    old & !value
                };
                if (old ^ self.pins) & RESET != 0 {
                    self.reset.push(self.pins & RESET != 0);
                }
                if !self.bytes.is_empty() {
                    ensure!(
                        (old ^ self.pins) & (DC | RESET) == 0,
                        "Mode changed within SPI transfer"
                    );
                    if self.pins & CS != 0 {
                        ensure!(!self.busy, "CS released while SPI busy");
                        let bytes = std::mem::take(&mut self.bytes);
                        let transfer = match (old & DC != 0, bytes.len()) {
                            (false, 1..=2) => PanelTransfer::Command(bytes),
                            (true, WIDTH) => PanelTransfer::Data(bytes),
                            #[cfg(test)]
                            (true, 1..WIDTH) if self.allow_column_spans => {
                                PanelTransfer::Data(bytes)
                            }
                            _ => bail!("Malformed LCD transfer"),
                        };
                        self.transfers.push(transfer);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub fn finish(&self) -> Result<()> {
        ensure!(
            self.bytes.is_empty() && !self.busy && self.pins & CS != 0,
            "Unfinished LCD transfer"
        );
        ensure!(
            self.reset == [true, false, true],
            "Incorrect reset sequence"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_width_mode_length_and_early_release() -> Result<()> {
        let mut bus = Bus::default();
        assert!(bus.write(DATA, 1, 0).is_err());
        bus.write(SET, 4, RESET | DC)?;
        assert!(bus.write(DATA, 2, 0).is_err());
        bus.write(DATA, 1, 42)?;
        assert!(bus.write(SET, 4, CS).is_err());
        let mut bus = Bus::default();
        bus.write(SET, 4, RESET | DC)?;
        bus.write(DATA, 1, 42)?;
        assert_eq!(bus.status()?, 0x80);
        assert_eq!(bus.status()?, 2);
        assert!(bus.write(SET, 4, CS).is_err());
        let mut bus = Bus::default();
        bus.write(SET, 4, RESET)?;
        bus.write(DATA, 1, 42)?;
        assert!(bus.write(SET, 4, DC).is_err());
        Ok(())
    }
}

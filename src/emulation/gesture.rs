use super::{Instrument, PanelButton, SCAN_INTERVAL_MS};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

/// Deterministic actions for replay and regression tests. The emulator sends
/// pin transitions only. A hold never calls a firmware menu directly.
#[derive(Debug, Copy, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Gesture {
    Wait {
        milliseconds: u32,
    },
    Press {
        button: PanelButton,
        milliseconds: u32,
    },
    Turn {
        detents: i8,
    },
    Down {
        button: PanelButton,
    },
    Up {
        button: PanelButton,
    },
}

impl Instrument {
    pub fn perform(&mut self, gesture: Gesture) -> Result<()> {
        match gesture {
            Gesture::Wait { milliseconds } => self.wait_for_display(milliseconds),
            Gesture::Down { button } => self.set_button(button, true),
            Gesture::Up { button } => self.set_button(button, false),
            Gesture::Press {
                button,
                milliseconds,
            } => {
                ensure!(milliseconds <= 30_000, "Hold exceeds 30 seconds");
                self.set_button(button, true)?;
                self.wait_for_display(milliseconds)?;
                self.set_button(button, false)?;
                self.wait_for_display(160)
            }
            Gesture::Turn { detents } => {
                ensure!(
                    detents.unsigned_abs() <= 64,
                    "At most 64 detents per action"
                );
                self.turn_encoder(detents);
                self.advance_scans(2 * u32::from(detents.unsigned_abs()) + 12)
            }
        }
    }

    fn wait_for_display(&mut self, milliseconds: u32) -> Result<()> {
        ensure!(milliseconds <= 30_000, "Wait exceeds 30 seconds");
        self.advance_scans(milliseconds.div_ceil(SCAN_INTERVAL_MS))
    }
}

use super::{Instrument, PanelButton, SCAN_INTERVAL_MS};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

/// Peripheral actions for replay. Menu logic always runs inside the guest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Gesture {
    Wait {
        milliseconds: u32,
    },
    Press {
        button: PanelButton,
        milliseconds: u32,
    },
    StoreUserProgram {
        program: super::UserProgram,
    },
    PowerCycle,
    ConnectUsb,
    ClockPulses {
        count: u16,
        bpm: u16,
    },
    Usb {
        #[serde(default)]
        cable: super::MidiCable,
        message: super::HostMessage,
    },
    Analog {
        control: super::AnalogControl,
        value: u16,
    },
    KeyDown {
        index: u8,
        travel_ticks: u16,
    },
    KeyUp {
        index: u8,
    },
    TurnKnob {
        number: u8,
        steps: i8,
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
            Gesture::StoreUserProgram { program } => self.store_user_program(&program),
            Gesture::PowerCycle => self.power_cycle(),
            Gesture::ConnectUsb => self.connect_usb(),
            Gesture::ClockPulses { count, bpm } => self.clock_pulses(count, bpm),
            Gesture::Usb { cable, message } => {
                self.send_usb(cable, &message)?;
                if matches!(
                    message,
                    super::HostMessage::TimingClock
                        | super::HostMessage::Start
                        | super::HostMessage::Continue
                        | super::HostMessage::Stop
                ) {
                    Ok(())
                } else {
                    self.advance_scans(12)
                }
            }
            Gesture::Analog { control, value } => self.set_analog(control, value),
            Gesture::KeyDown {
                index,
                travel_ticks,
            } => self.set_key(index, true, travel_ticks),
            Gesture::KeyUp { index } => self.set_key(index, false, 0),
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
            Gesture::TurnKnob { number, steps } => {
                ensure!(steps.unsigned_abs() <= 64, "At most 64 steps per action");
                self.turn_knob(number, steps)?;
                self.advance_scans(2 * u32::from(steps.unsigned_abs()) + 12)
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

    fn clock_pulses(&mut self, count: u16, bpm: u16) -> Result<()> {
        ensure!(
            (30..=300).contains(&bpm) && (1..=360).contains(&count),
            "Expected 30..300 BPM and 1..360 clock pulses"
        );
        // Quantize cumulative time, keeping fractional scan error below 10 ms.
        let per_minute = 24 * u32::from(bpm) * SCAN_INTERVAL_MS;
        let mut elapsed = 0;
        for pulse in 1..=u32::from(count) {
            self.send_usb(super::MidiCable::Midi, &super::HostMessage::TimingClock)?;
            let deadline = (pulse * 60_000).div_ceil(per_minute);
            self.advance_scans(deadline - elapsed)?;
            elapsed = deadline;
        }
        Ok(())
    }

    fn wait_for_display(&mut self, milliseconds: u32) -> Result<()> {
        ensure!(milliseconds <= 30_000, "Wait exceeds 30 seconds");
        self.advance_scans(milliseconds.div_ceil(SCAN_INTERVAL_MS))
    }
}

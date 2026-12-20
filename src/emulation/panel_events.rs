//! Observe the firmware's own handlers after scanning and debounce.
use super::execution_trace::MachineState;
use crate::firmware::routines::*;
use anyhow::Result;
use serde::Serialize;
use unicorn_engine::{RegisterARM, Unicorn};

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelAction {
    Press,
    Release,
    Turn,
}

#[derive(Debug, Serialize)]
pub struct PanelEvent {
    pub scan: u32,
    pub action: PanelAction,
    pub control_id: u8,
    pub value: i16,
}

pub(super) fn record(cpu: &mut Unicorn<MachineState>, routine: Routine) -> Result<()> {
    let action = match routine {
        HANDLE_BUTTON_PRESS => PanelAction::Press,
        HANDLE_BUTTON_RELEASE => PanelAction::Release,
        HANDLE_ENCODER_TURN => PanelAction::Turn,
        _ => return Ok(()),
    };
    let event = PanelEvent {
        scan: cpu.get_data().trace.synthetic_ticks,
        action,
        control_id: cpu.reg_read(RegisterARM::R1)? as u8,
        value: cpu.reg_read(RegisterARM::R2)? as i16,
    };
    let recent = &mut cpu.get_data_mut().panel_events;
    if recent.len() == 256 {
        recent.pop_front();
    }
    recent.push_back(event);
    Ok(())
}

use crate::display::PanelTransfer;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Serialize)]
pub struct ExecutionTrace {
    pub calls: BTreeMap<&'static str, usize>,
    pub samples: Vec<RoutineEntry>,
    pub delay_arguments: Vec<u32>,
    pub initialization: Vec<PanelTransfer>,
    pub transfers: Vec<PanelTransfer>,
    pub register_accesses: BTreeMap<String, RegisterAccess>,
    pub synthetic_ticks: u32,
}

#[derive(Serialize)]
pub struct RoutineEntry {
    pub routine: &'static str,
    pub program_counter: u64,
    pub link_register: u64,
    pub arguments: [u32; 4],
}

#[derive(Default, Serialize)]
pub struct RegisterAccess {
    pub first_program_counter: u64,
    pub reads: usize,
    pub writes: usize,
}

#[derive(Default)]
pub(super) struct MachineState {
    pub lcd: Option<Box<super::lcd_trace::Trace>>,
    pub trace: ExecutionTrace,
    pub visited_blocks: Vec<bool>,
    pub stop_reason: Option<String>,
    pub running_scheduler: bool,
    pub encoder_rejections: std::collections::VecDeque<super::EncoderRejection>,
    pub panel_events: std::collections::VecDeque<super::PanelEvent>,
    pub erased_pages: std::collections::VecDeque<u32>,
    pub serial: super::midi_output::SerialOutput,
    pub pending_clock_updates: u32,
    pub pause_at: u32,
    pub panel: Option<super::panel_inputs::PanelInputs>,
    pub unmapped_read: Option<u64>,
}

impl ExecutionTrace {
    pub(super) fn finish_initialization(&mut self) {
        self.initialization = std::mem::take(&mut self.transfers);
    }
}

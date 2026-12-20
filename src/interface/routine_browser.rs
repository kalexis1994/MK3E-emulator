use eframe::egui;
use keylab61_lab::emulation::ExecutionTrace;
use keylab61_lab::firmware::{
    ApplicationImage,
    routines::{ROUTINES, Routine, WRITE_PIXEL},
};

pub(super) struct RoutineBrowser {
    selected: Routine,
    listing: String,
}

impl Default for RoutineBrowser {
    fn default() -> Self {
        Self {
            selected: WRITE_PIXEL,
            listing: String::new(),
        }
    }
}

impl RoutineBrowser {
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        image: &ApplicationImage,
        trace: Option<&ExecutionTrace>,
    ) {
        let previous = self.selected;
        egui::ComboBox::from_label("Thumb")
            .width(235.)
            .selected_text(self.selected.name)
            .show_ui(ui, |ui| {
                for &routine in ROUTINES {
                    ui.selectable_value(&mut self.selected, routine, routine.name);
                }
            });
        if previous != self.selected || self.listing.is_empty() {
            self.listing = image
                .disassemble(self.selected.address, 40)
                .unwrap_or_else(|error| error.to_string());
        }
        if let Some(trace) = trace {
            let calls = trace
                .calls
                .get(self.selected.name)
                .copied()
                .unwrap_or_default();
            ui.label(format!("{calls} calls in the last display render"));
            if let Some(sample) = trace
                .samples
                .iter()
                .find(|sample| sample.routine == self.selected.name)
            {
                let [first, second, third, fourth] = sample.arguments;
                ui.monospace(format!(
                    "R0 {first:08X}   R1 {second:08X}   R2 {third:08X}   R3 {fourth:08X}"
                ));
            }
        }
        egui::ScrollArea::both()
            .id_salt(self.selected.name)
            .show(ui, |ui| {
                ui.monospace(&self.listing);
            });
    }
}

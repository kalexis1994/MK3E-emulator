use super::{
    InputState,
    panel::Panel,
    session::{self, Session},
};
use anyhow::Result;
use eframe::egui;
use keylab61_lab::emulation::{CustomFirmware, PanelButton};
use std::collections::HashSet;

pub(in crate::interface) struct CustomView {
    pub(super) guest: CustomFirmware,
    panel: Panel,
    held: HashSet<PanelButton>,
    last: String,
    error: Option<String>,
}

impl CustomView {
    pub fn new() -> Result<Self> {
        Ok(Self {
            guest: CustomFirmware::power_on()?,
            panel: Panel::default(),
            held: HashSet::new(),
            last: "Idle".into(),
            error: None,
        })
    }

    pub fn show(&mut self, context: &egui::Context) {
        if let Err(error) = self.draw(context) {
            self.error = Some(format!("{error:#}"));
            context.request_repaint();
        }
    }

    fn draw(&mut self, context: &egui::Context) -> Result<()> {
        let mut inputs = InputState::read(context);
        let actions = egui::CentralPanel::default()
            .show(context, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                }
                self.panel
                    .show(ui, Session::Custom(&self.guest, &self.last), &mut inputs)
            })
            .inner;
        if actions.restart || actions.power_cycle {
            *self = Self::new()?;
            context.request_repaint();
            return Ok(());
        }
        if actions.export {
            session::export_lcd(self.guest.display())?;
        }
        if self.error.is_none() {
            let pressed = inputs.down.difference(&self.held).copied();
            let previous = self.guest.frame_number();
            self.guest.input(pressed.clone(), inputs.detents)?;
            if self.guest.frame_number() != previous {
                self.last = if inputs.detents != 0 {
                    format!("Turn {:+}", inputs.detents)
                } else {
                    format!("{:?}", pressed.into_iter().next().unwrap())
                };
                context.request_repaint();
            }
            self.held = inputs.down;
        }
        Ok(())
    }
}

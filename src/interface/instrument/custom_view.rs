use super::{
    InputState,
    panel::Panel,
    session::{self, Session},
};
use anyhow::Result;
use eframe::egui;
use keylab61_lab::emulation::{CustomFirmware, PanelButton, VirtualCable};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub(in crate::interface) struct CustomView {
    pub(super) guest: CustomFirmware,
    cable: Option<VirtualCable>,
    retry_at: Instant,
    started: Instant,
    panel: Panel,
    held: HashSet<PanelButton>,
    last: String,
    error: Option<String>,
}

impl CustomView {
    pub fn new() -> Result<Self> {
        Ok(Self {
            guest: CustomFirmware::power_on()?,
            retry_at: Instant::now(),
            started: Instant::now(),
            cable: None,
            panel: Panel::default(),
            held: HashSet::new(),
            last: "Idle".into(),
            error: None,
        })
    }

    pub fn suspend(&mut self) {
        self.cable = None;
        self.held.clear();
        if let Err(error) = self.guest.scan([], 0, 0) {
            self.error = Some(error.to_string());
        }
        if let Err(error) = self.guest.detach() {
            self.error = Some(error.to_string());
        }
    }

    pub fn show(&mut self, context: &egui::Context) {
        if let Err(error) = self.draw(context) {
            self.error = Some(format!("{error:#}"));
            context.request_repaint();
        }
    }

    fn draw(&mut self, context: &egui::Context) -> Result<()> {
        if self.guest.standalone() {
            self.cable = None;
        } else if self.error.is_none() {
            if self.cable.is_none() && Instant::now() >= self.retry_at {
                match VirtualCable::bind(VirtualCable::PORT) {
                    Ok(cable) => self.cable = Some(cable),
                    Err(_) => self.retry_at = Instant::now() + Duration::from_secs(1),
                }
            }
            if let Some(cable) = &mut self.cable {
                cable.poll(&mut self.guest)?;
            }
            context.request_repaint_after(Duration::from_millis(if self.guest.linked() {
                8
            } else {
                50
            }));
        }
        let mut inputs = InputState::read(context);
        if self.guest.linked()
            && context.input(|i| i.key_down(egui::Key::Escape) || i.key_pressed(egui::Key::Escape))
        {
            inputs.down.remove(&PanelButton::Soft1);
            inputs.down.insert(PanelButton::Soft4);
        }
        let actions = egui::CentralPanel::default()
            .show(context, |ui| {
                if let Some(error) = &self.error {
                    ui.colored_label(egui::Color32::LIGHT_RED, error);
                } else if !self.guest.standalone() && self.cable.is_none() {
                    ui.colored_label(
                        egui::Color32::LIGHT_YELLOW,
                        "KeyLab link unavailable on localhost:47861. Retrying...",
                    );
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
            let pressed = inputs.down.difference(&self.held).next().copied();
            if self.held != inputs.down || inputs.detents != 0 || !inputs.down.is_empty() {
                self.guest.scan(
                    inputs.down.iter().copied(),
                    inputs.detents,
                    self.started.elapsed().as_millis() as u32,
                )?;
                if inputs.detents != 0 {
                    self.last = format!("Turn {:+}", inputs.detents);
                } else if let Some(key) = pressed {
                    self.last = format!("{key:?}");
                }
                if pressed.is_some() || self.held != inputs.down || inputs.detents != 0 {
                    context.request_repaint();
                }
            }
            self.held = inputs.down;
        }
        Ok(())
    }
}

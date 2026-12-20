use super::native_view::NativeView;
use super::{
    InputState,
    panel::Panel,
    session::{self, Session},
};
use anyhow::Result;
use eframe::egui;
use keylab61_lab::emulation::CableEndpoint;
use keylab61_lab::emulation::{CustomFirmware, PanelButton, VirtualCable};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

pub(in crate::interface) struct CustomView {
    pub(super) guest: CustomFirmware,
    pub(super) native: Option<NativeView>,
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
            native: None,
            retry_at: Instant::now(),
            started: Instant::now(),
            cable: None,
            panel: Panel::default(),
            held: HashSet::new(),
            last: "Idle".into(),
            error: None,
        })
    }

    pub fn enable_native(&mut self) -> Result<()> {
        self.native = Some(NativeView::new()?);
        Ok(())
    }

    pub fn suspend(&mut self) {
        self.cable = None;
        self.held.clear();
        if let Some(native) = &mut self.native {
            if let Err(error) = native
                .advance(&InputState::default())
                .and_then(|_| native.detach())
            {
                self.error = Some(error.to_string());
            }
            return;
        }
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
                if let Some(native) = &mut self.native {
                    cable.poll(native)?;
                } else {
                    cable.poll(&mut self.guest)?;
                }
            }
            context.request_repaint_after(Duration::from_millis(
                if self.guest.linked() || self.native.is_some() {
                    8
                } else {
                    50
                },
            ));
        }
        let mut inputs = InputState::read(context);
        inputs.preview_banks = self.native.as_ref().is_some_and(|n| !n.linked);
        if (self.guest.linked() || self.native.as_ref().is_some_and(|n| n.linked))
            && context.input(|i| i.key_down(egui::Key::Escape) || i.key_pressed(egui::Key::Escape))
        {
            inputs.down.remove(&PanelButton::Soft1);
            inputs.down.insert(PanelButton::Soft4);
        }
        let session = match &self.native {
            Some(native) => native.session()?,
            None => Session::Custom(&self.guest, &self.last),
        };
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
                self.panel.show(ui, session, &mut inputs)
            })
            .inner;
        if actions.restart || actions.power_cycle {
            let native = self.native.is_some();
            *self = Self::new()?;
            if native {
                self.enable_native()?;
            }
            context.request_repaint();
            return Ok(());
        }
        if actions.export {
            session::export_lcd(session.display().0)?;
        }
        if self.error.is_none() {
            if let Some(native) = &mut self.native {
                return native.advance(&inputs);
            }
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

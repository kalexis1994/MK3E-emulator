mod display_inspector;
mod instrument;
mod routine_browser;
mod scene_editor;
mod theme;

use crate::output_files::write_scene_outputs;
use anyhow::Result;
use eframe::egui;
use keylab61_lab::{
    display::Scene,
    emulation::{RenderedScene, render_scene},
    firmware::ApplicationImage,
};
use std::path::PathBuf;

pub fn open(
    image: ApplicationImage,
    source: String,
    output: PathBuf,
    editor: bool,
    gestures: Vec<keylab61_lab::emulation::Gesture>,
) -> Result<()> {
    let keyboard = instrument::InstrumentView::new(&image, &gestures)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1340., 810.])
            .with_min_inner_size([900., 560.]),
        ..Default::default()
    };
    eframe::run_native(
        "KeyLab 61 | Firmware Lab",
        options,
        Box::new(move |context| {
            theme::install(&context.egui_ctx);
            let mut lab = FirmwareLab::new(image, source, output, keyboard, editor);
            if editor {
                lab.refresh(&context.egui_ctx);
            } else {
                lab.keyboard.resume();
            }
            Ok(Box::new(lab))
        }),
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}

struct FirmwareLab {
    keyboard: instrument::InstrumentView,
    editor: bool,
    image: ApplicationImage,
    source: String,
    output: PathBuf,
    result: Option<RenderedScene>,
    preview: display_inspector::DisplayInspector,
    browser: routine_browser::RoutineBrowser,
    error: Option<String>,
}

impl FirmwareLab {
    fn new(
        image: ApplicationImage,
        source: String,
        output: PathBuf,
        keyboard: instrument::InstrumentView,
        editor: bool,
    ) -> Self {
        Self {
            keyboard,
            editor,
            image,
            source,
            output,
            result: None,
            preview: Default::default(),
            browser: Default::default(),
            error: None,
        }
    }

    fn refresh(&mut self, context: &egui::Context) {
        match self.render_and_save() {
            Ok(result) => {
                self.preview.update(context, &result);
                self.result = Some(result);
                self.error = None;
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
    }

    fn render_and_save(&self) -> Result<RenderedScene> {
        let scene = Scene::parse(&self.source)?;
        let result = render_scene(&self.image, &scene)?;
        write_scene_outputs(&self.output, &self.image, &scene, &result)?;
        Ok(result)
    }
}

impl eframe::App for FirmwareLab {
    fn update(&mut self, context: &egui::Context, _: &mut eframe::Frame) {
        let was_editor = self.editor;
        theme::header(context, &mut self.editor);
        if !self.editor {
            if was_editor {
                self.keyboard.resume();
            }
            self.keyboard.show(context, &self.image);
            return;
        }
        if !was_editor && self.result.is_none() {
            self.refresh(context);
        }
        egui::SidePanel::right("scene")
            .resizable(true)
            .default_width(660.)
            .width_range(320.0..=840.0)
            .show(context, |ui| {
                if scene_editor::edit(ui, &mut self.source, &mut self.error, &self.output) {
                    self.refresh(context);
                }
            });
        egui::CentralPanel::default().show(context, |ui| {
            if let Some(result) = &self.result {
                self.preview.show(ui, result);
            }
            ui.separator();
            self.browser.show(
                ui,
                &self.image,
                self.result.as_ref().map(|result| &result.trace),
            );
        });
    }
}

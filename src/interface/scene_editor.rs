use anyhow::{Result, ensure};
use eframe::egui::{self, Color32, RichText};
use std::{fs, path::Path};

pub(super) fn edit(
    ui: &mut egui::Ui,
    source: &mut String,
    error: &mut Option<String>,
    output: &Path,
) -> bool {
    ui.heading("Display scene");
    let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
    let shortcut_pressed = ui.input_mut(|input| input.consume_shortcut(&shortcut));
    let render = ui
        .horizontal_wrapped(|ui| {
            let render = ui
                .add(
                    egui::Button::new(
                        RichText::new("Render    Ctrl+Enter")
                            .strong()
                            .color(Color32::from_rgb(10, 32, 35)),
                    )
                    .fill(Color32::from_rgb(113, 224, 195)),
                )
                .clicked();
            let mut loaded = false;
            if ui.button("Open…").clicked() {
                match open_scene(source) {
                    Ok(changed) => loaded = changed,
                    Err(problem) => *error = Some(problem.to_string()),
                }
            }
            if ui.button("Save as…").clicked()
                && let Err(problem) = save_scene(source)
            {
                *error = Some(problem.to_string());
            }
            render || loaded || shortcut_pressed
        })
        .inner;
    if let Some(problem) = error {
        ui.colored_label(egui::Color32::LIGHT_RED, problem.as_str());
    } else {
        ui.label(format!("Verified output in {}", output.display()));
    }
    ui.separator();
    ui.label("Layers run from top to bottom. Fonts use printable ASCII.");
    ui.monospace("small  11 px      large  15 px      x  0–127      y  0–63");
    let height = ui.available_height();
    egui::ScrollArea::both()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(source)
                    .code_editor()
                    .font(egui::FontId::monospace(13.))
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(0., height - 10.)),
            );
        });
    render
}

fn open_scene(source: &mut String) -> Result<bool> {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("JSON scene", &["json"])
        .pick_file()
    else {
        return Ok(false);
    };
    *source = fs::read_to_string(path)?;
    Ok(true)
}

fn save_scene(source: &str) -> Result<()> {
    if let Some(path) = rfd::FileDialog::new()
        .set_file_name("my-scene.json")
        .add_filter("JSON scene", &["json"])
        .save_file()
    {
        ensure!(
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("json")),
            "Choose a .json file"
        );
        fs::write(path, source)?;
    }
    Ok(())
}

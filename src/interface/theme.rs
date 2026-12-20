use super::Workspace;
use eframe::egui::{self, Align2, Color32, FontId, Rect, pos2, vec2};

const MINT: Color32 = Color32::from_rgb(113, 224, 195);
pub(super) fn install(context: &egui::Context) {
    install_panel_font(context);
    let mut style = (*context.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = Color32::from_rgb(19, 26, 35);
    style.visuals.extreme_bg_color = Color32::from_rgb(10, 17, 25);
    style.visuals.override_text_color = Some(Color32::from_rgb(211, 223, 235));
    style.visuals.selection.bg_fill = Color32::from_rgb(20, 90, 100);
    style.spacing.item_spacing = egui::vec2(9., 7.);
    style.spacing.button_padding = egui::vec2(10., 5.);
    style.spacing.window_margin = egui::Margin::same(14);
    context.set_style(style);
}

const PANEL_FONT: &str = "Control legends";

fn install_panel_font(context: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut faces = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Some(root) = std::env::var_os("WINDIR")
        && let Ok(bytes) = std::fs::read(std::path::PathBuf::from(root).join("Fonts/seguisb.ttf"))
    {
        fonts.font_data.insert(
            "Segoe UI Semibold".into(),
            egui::FontData::from_owned(bytes).into(),
        );
        faces.insert(0, "Segoe UI Semibold".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name(PANEL_FONT.into()), faces);
    context.set_fonts(fonts);
}

pub(super) fn panel_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(PANEL_FONT.into()))
}

pub(super) fn header(context: &egui::Context, workspace: &mut Workspace) {
    egui::TopBottomPanel::top("title")
        .exact_height(52.)
        .show(context, |ui| {
            let bounds = ui.max_rect().shrink2(vec2(16., 0.));
            let x = bounds.left();
            let y = bounds.center().y;
            let paint = ui.painter();
            for (index, height) in [14., 23., 18., 10.].into_iter().enumerate() {
                paint.rect_filled(
                    Rect::from_center_size(pos2(x + 3. + index as f32 * 6., y), vec2(4., height)),
                    1.5,
                    MINT,
                );
            }
            paint.text(
                pos2(x + 36., y),
                Align2::LEFT_CENTER,
                "KeyLab 61",
                FontId::proportional(19.),
                Color32::WHITE,
            );
            let grey = Color32::from_rgb(154, 173, 191);
            paint.text(
                pos2(x + 136., y + 1.),
                Align2::LEFT_CENTER,
                "Essential mk3",
                FontId::proportional(14.),
                grey,
            );
            let right = bounds.right();
            if bounds.width() >= 1020. {
                let version = match workspace {
                    Workspace::Custom => "Rust   /   UI prototype",
                    _ => "Firmware 1.2.1   /   Build 746",
                };
                paint.text(
                    pos2(right - 86., y),
                    Align2::RIGHT_CENTER,
                    version,
                    FontId::proportional(13.),
                    grey,
                );
            }
            paint.rect_filled(
                Rect::from_center_size(pos2(right - 33., y), vec2(68., 23.)),
                5.,
                Color32::from_rgb(27, 55, 58),
            );
            paint.text(
                pos2(right - 33., y),
                Align2::CENTER_CENTER,
                "OFFLINE",
                FontId::monospace(12.),
                MINT,
            );
            let tabs = Rect::from_center_size(bounds.center(), vec2(330., 34.));
            ui.painter()
                .rect_filled(tabs, 7., Color32::from_rgb(9, 16, 23));
            for (target, title, offset) in [
                (Workspace::Arturia, "Arturia 1.2.1", -108.),
                (Workspace::Custom, "Custom Rust", 0.),
                (Workspace::Scene, "Scene editor", 108.),
            ] {
                let rect =
                    Rect::from_center_size(tabs.center() + vec2(offset, 0.), vec2(103., 28.));
                let tab = ui
                    .interact(rect, ui.id().with(title), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if tab.clicked() {
                    *workspace = target;
                    context.request_repaint();
                }
                let active = *workspace == target;
                if active || tab.hovered() {
                    ui.painter().rect_filled(
                        rect,
                        5.,
                        if active {
                            Color32::from_rgb(32, 71, 76)
                        } else {
                            Color32::from_rgb(35, 46, 57)
                        },
                    );
                }
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    title,
                    FontId::proportional(13.),
                    if active { MINT } else { grey },
                );
            }
        });
}

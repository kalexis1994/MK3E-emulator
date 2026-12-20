use super::{
    controls,
    encoder::Encoder,
    input_state::InputState,
    keybed,
    performance::PerformanceControls,
    session::{Actions, session_controls, shortcuts},
    surface::{self, INK, MINT, MUTED, Surface, label},
};
use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use keylab61_lab::{
    display::{HEIGHT, WIDTH},
    emulation::Instrument,
};

#[derive(Default)]
pub struct Panel {
    screen: Option<TextureHandle>,
    displayed_frame: u64,
    encoder: Encoder,
    performance: PerformanceControls,
}

pub(super) struct Layout {
    pub surface: Surface,
    pub monitor: Rect,
    pub encoder: Pos2,
    pub status: Rect,
}

impl Layout {
    pub fn fit(area: Rect) -> Self {
        let width = (area.width() - 32.).min(1830.);
        let center = area.center().x;
        let height = area.height() - 48.;
        let deck_height = (width * surface::HEIGHT / surface::WIDTH).min(height * 0.55);
        let top_height = height - deck_height;
        let monitor_scale = ((top_height - 67.) / 64.)
            .min(width / 400.)
            .clamp(1.5, 4.)
            .floor()
            .max(1.5);
        let top_center = area.top() + top_height * 0.5;
        let monitor = Rect::from_center_size(
            pos2(center, top_center - 19.),
            vec2(WIDTH as f32, HEIGHT as f32) * monitor_scale,
        );
        let deck = Rect::from_center_size(
            pos2(center, area.top() + top_height + deck_height * 0.5),
            vec2(width, deck_height),
        );
        let offset = (width * 0.324).min(520.);
        Self {
            surface: Surface::fit(deck),
            monitor,
            encoder: pos2(center + offset, top_center - 4.),
            status: Rect::from_center_size(
                pos2(center - offset, top_center),
                vec2((width * 0.246).min(275.), top_height.min(224.) - 20.),
            ),
        }
    }
}

impl Panel {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        instrument: &Instrument,
        inputs: &mut InputState,
    ) -> Actions {
        let area = ui.available_rect_before_wrap();
        inputs.lights = *instrument.lights();
        let layout = Layout::fit(area);
        self.refresh_lcd(ui, instrument);
        let actions = session_controls(ui, layout.status, instrument);
        ui.push_id("magnified", |ui| {
            self.monitor(ui, &layout, inputs);
        });
        let deck = layout.surface;
        deck.shell(ui.painter());
        controls::switches(ui, deck, inputs);
        self.performance.show(ui, deck, inputs);
        self.center_console(ui, deck, inputs);
        self.encoder.rotate(inputs.detents);
        keybed::show(ui, deck, inputs);
        shortcuts(ui, area);
        actions
    }

    fn monitor(&mut self, ui: &mut Ui, layout: &Layout, inputs: &mut InputState) {
        let lcd = layout.monitor;
        let keys = Rect::from_min_size(lcd.left_bottom() + vec2(0., 11.), vec2(lcd.width(), 27.));
        let case = lcd.union(keys).expand(11.);
        ui.painter()
            .rect_filled(case.expand(1.), 11., Color32::from_rgb(47, 61, 74));
        ui.painter()
            .rect_filled(case, 10., Color32::from_rgb(7, 12, 18));
        self.display(ui, lcd);
        controls::contextual(ui, keys, inputs);
        let center = layout.encoder;
        let radius = (layout.status.height() * 0.31).clamp(39., 64.);
        self.encoder.show(ui, center, radius, inputs);
        label(
            ui.painter(),
            center - vec2(0., radius + 24.),
            "MAIN ENCODER",
            12.,
            MINT,
        );
        label(
            ui.painter(),
            center + vec2(0., radius + 23.),
            "Scroll or drag to turn",
            13.,
            MUTED,
        );
        label(
            ui.painter(),
            center + vec2(0., radius + 42.),
            "Click to select",
            13.,
            MUTED,
        );
    }

    fn center_console(&mut self, ui: &mut Ui, deck: Surface, inputs: &mut InputState) {
        let case = deck.rect(688., 78., 108., 145.);
        ui.painter()
            .rect_filled(case, 4., Color32::from_rgb(7, 8, 12));
        label(
            ui.painter(),
            deck.point(688., 16.),
            "A R T U R I A",
            9. * deck.scale,
            Color32::WHITE,
        );
        self.display(ui, deck.rect(688., 45., 84., 42.));
        controls::contextual(ui, deck.rect(688., 83., 92., 16.), inputs);
        self.encoder
            .show(ui, deck.point(688., 121.), 20. * deck.scale, inputs);
        for channel in 0..16 {
            label(
                ui.painter(),
                deck.point(49.4 + 34.89 * channel as f32, 149.),
                &(channel + 1).to_string(),
                8. * deck.scale,
                INK,
            );
        }
    }

    fn refresh_lcd(&mut self, ui: &Ui, instrument: &Instrument) {
        if self.displayed_frame == instrument.frame_number() {
            return;
        }
        let bytes = instrument.display().bytes();
        let pixels = (0..HEIGHT * WIDTH)
            .map(|index| {
                let (x, y) = (index % WIDTH, index / WIDTH);
                if bytes[(y / 8) * WIDTH + x] & (1 << (y % 8)) != 0 {
                    Color32::from_rgb(14, 42, 50)
                } else {
                    let dim = (y as f32 * 0.12) as u8;
                    Color32::from_rgb(183 - dim, 229 - dim, 235 - dim)
                }
            })
            .collect();
        self.screen = Some(ui.ctx().load_texture(
            "Firmware LCD",
            ColorImage::new([WIDTH, HEIGHT], pixels),
            TextureOptions {
                minification: egui::TextureFilter::Linear,
                ..TextureOptions::NEAREST
            },
        ));
        self.displayed_frame = instrument.frame_number();
    }

    fn display(&self, ui: &Ui, rect: Rect) {
        if let Some(texture) = &self.screen {
            ui.painter().image(
                texture.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
    }
}

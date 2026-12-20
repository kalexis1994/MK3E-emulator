use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use keylab61_lab::{
    display::{Framebuffer, HEIGHT, WIDTH},
    emulation::RenderedScene,
    firmware::memory_layout::FRAMEBUFFER,
};

#[derive(Default)]
pub(super) struct DisplayInspector {
    textures: Option<[TextureHandle; 2]>,
    show_startup: bool,
}

impl DisplayInspector {
    pub(super) fn update(&mut self, context: &egui::Context, result: &RenderedScene) {
        let texture = |name, frame: &Framebuffer| {
            let pixels = ColorImage::from_rgb([WIDTH, HEIGHT], &frame.rgb_pixels(1));
            context.load_texture(name, pixels, TextureOptions::NEAREST)
        };
        self.textures = Some([
            texture("Scene", &result.frame),
            texture("Startup", &result.startup),
        ]);
    }

    pub(super) fn show(&mut self, ui: &mut egui::Ui, result: &RenderedScene) {
        let Some(textures) = &self.textures else {
            return;
        };
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.show_startup, false, "Scene");
            ui.selectable_value(&mut self.show_startup, true, "Startup");
            ui.label("128 × 64   /   SPI");
            if !self.show_startup {
                ui.label("1,024 bytes verified against RAM");
            }
        });
        let scale = (ui.available_width() / WIDTH as f32)
            .min(ui.available_height() * 0.58 / HEIGHT as f32)
            .floor()
            .max(1.);
        let texture = &textures[self.show_startup as usize];
        let response = ui.image((texture.id(), texture.size_vec2() * scale));
        let message = response.hover_pos().and_then(|position| {
            let local = (position - response.rect.min) / scale;
            let (x, y) = (local.x as usize, local.y as usize);
            let (offset, bit) = Framebuffer::locate_pixel(x, y)?;
            let (byte, location) = if self.show_startup {
                (result.startup.bytes()[offset], format!("SPI +{offset}"))
            } else {
                (
                    result.frame.bytes()[offset],
                    format!("0x{:08X}", FRAMEBUFFER + offset as u32),
                )
            };
            Some(format!(
                "({x}, {y})   {location}   0x{byte:02X}   bit {bit} = {}",
                (byte >> bit) & 1
            ))
        });
        ui.monospace(message.unwrap_or_else(|| "Hover over the display to inspect a pixel".into()));
    }
}

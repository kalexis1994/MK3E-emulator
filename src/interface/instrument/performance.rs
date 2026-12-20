//! Auxiliary encoders use the guest scan matrix. Pressure, fader and wheel
//! gestures feed ADC channels. Pad illumination comes from the guest.
use super::surface::{INK, Surface, gradient, label};
use super::{backlight::lamp, input_state::InputState};
use eframe::egui::{self, Color32, Rect, Stroke, Ui, Vec2, vec2};
use keylab61_lab::emulation::{AnalogControl, INITIAL_FADERS};

pub struct PerformanceControls {
    knobs: [f32; 9],
    rotation: [f32; 9],
    faders: [f32; 9],
    wheels: [f32; 2],
}

impl Default for PerformanceControls {
    fn default() -> Self {
        Self {
            knobs: [0.5; 9],
            rotation: [0.; 9],
            faders: INITIAL_FADERS.map(|value| value as f32 / 4095.),
            wheels: [0.5, 0.],
        }
    }
}

impl PerformanceControls {
    pub fn show(&mut self, ui: &mut Ui, surface: Surface, inputs: &mut InputState) {
        pads(ui, surface, inputs);
        let previous = self.wheels;
        wheels(ui, surface, &mut self.wheels);
        for (index, control) in [AnalogControl::Pitch, AnalogControl::Modulation]
            .into_iter()
            .enumerate()
        {
            if previous[index] != self.wheels[index] {
                inputs
                    .analog
                    .push((control, (self.wheels[index] * 4095.).round() as u16));
            }
        }
        for index in 0..9 {
            let x = 917. + 40. * index as f32;
            let channel = index + 1;
            let knob = surface.rect(x, 34., 32., 32.);
            let response = ui
                .interact(knob, ui.id().with(("knob", channel)), egui::Sense::drag())
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text(format!("Encoder {channel}  ·  Scroll or drag"));
            let remainder = &mut self.rotation[index];
            if response.dragged() {
                let delta = response.drag_delta();
                *remainder += (delta.x - delta.y) / 5.;
            }
            if response.hovered() {
                *remainder += super::encoder::wheel_steps(ui);
            }
            let steps = remainder.trunc().clamp(-16., 16.) as i8;
            *remainder -= steps as f32;
            inputs.knob_steps[index] = steps;
            self.knobs[index] = (self.knobs[index] + steps as f32 / 32.).rem_euclid(1.);
            draw_knob(ui, knob, self.knobs[index]);
            let previous = self.faders[index];
            let rail = surface.rect(x, 95., 27., 62.);
            adjust(
                ui,
                rail,
                &format!("Fader {channel}"),
                &mut self.faders[index],
            );
            if previous != self.faders[index] {
                inputs.analog.push((
                    AnalogControl::Fader(channel as u8),
                    (self.faders[index] * 4095.).round() as u16,
                ));
            }
            draw_fader(ui, rail, self.faders[index]);
            label(
                ui.painter(),
                surface.point(x, 142.),
                &channel.to_string(),
                (10. * surface.scale).max(8.),
                INK,
            );
        }
    }
}

fn adjust(ui: &mut Ui, rect: Rect, name: &str, value: &mut f32) -> bool {
    let response = ui.interact(rect, ui.id().with(name), egui::Sense::click_and_drag());
    let held = response.is_pointer_button_down_on();
    if (held || response.clicked())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        *value = (rect.bottom() - pointer.y) / rect.height();
    }
    if response.hovered() {
        *value += ui.input(|input| input.raw_scroll_delta.y) / 720.;
    }
    if response.double_clicked() {
        *value = 0.5;
    }
    *value = value.clamp(0., 1.);
    response
        .on_hover_cursor(egui::CursorIcon::ResizeVertical)
        .on_hover_text(format!(
            "{name}   ·   ADC {}",
            (*value * 4095.).round() as u16
        ));
    held
}

fn pads(ui: &mut Ui, surface: Surface, inputs: &mut InputState) {
    for index in 0..8 {
        let number = index + 1;
        let rect = surface.rect(
            276. + 49. * (index % 4) as f32,
            50. + 50. * (index / 4) as f32,
            44.,
            44.,
        );
        let response = ui
            .interact(rect, ui.id().with(("pad", number)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("Pad {number}  ·  Analog input"));
        let active = response.is_pointer_button_down_on() || response.clicked();
        if active {
            let pressure = response.interact_pointer_pos().map_or(0.85, |point| {
                ((rect.bottom() - point.y) / rect.height()).clamp(0., 1.)
            });
            inputs.pad_pressure[index] = (1700. + pressure * 2395.) as u16;
        }
        let edge = lamp(inputs.lights.pads()[index]);
        let paint = ui.painter();
        paint.rect_filled(rect.expand(2.), 4., edge.gamma_multiply(0.21));
        paint.rect_filled(rect, 3., edge);
        paint.rect_filled(
            rect.shrink(1.5),
            2.,
            if active {
                Color32::from_rgb(25, 94, 89)
            } else {
                Color32::from_rgb(21, 21, 26)
            },
        );
        paint.hline(
            (rect.left() + 3.)..=(rect.right() - 3.),
            rect.top() + 2.5,
            Stroke::new(1.0_f32, Color32::from_white_alpha(35)),
        );
        paint.text(
            rect.left_bottom() + vec2(8., -8.) * surface.scale,
            egui::Align2::CENTER_CENTER,
            number.to_string(),
            crate::interface::theme::panel_font((9.5 * surface.scale).max(7.)),
            edge,
        );
    }
}

fn wheels(ui: &mut Ui, surface: Surface, levels: &mut [f32; 2]) {
    for (index, name) in ["Pitch", "Mod"].into_iter().enumerate() {
        let x = 38. + 42. * index as f32;
        let rect = surface.rect(x, 58., 21., 82.);
        let held = adjust(ui, rect, name, &mut levels[index]);
        if index == 0 && !held {
            levels[index] = 0.5;
        }
        let paint = ui.painter();
        paint.rect_filled(rect.expand(1.), 4., Color32::from_gray(79));
        paint.rect_filled(rect, 3., Color32::from_gray(12));
        for rib in 1..25 {
            let fraction = rib as f32 / 26.;
            let brightness = 26. + 43. * (fraction * std::f32::consts::PI).sin().powi(3);
            paint.hline(
                (rect.left() + 2.)..=(rect.right() - 2.),
                rect.top() + rect.height() * fraction,
                Stroke::new(1.3 * surface.scale, Color32::from_gray(brightness as u8)),
            );
        }
        let grip = surface.rect(x, 58. + (0.5 - levels[index]) * 58., 22., 12.);
        paint.rect_filled(grip, 2., Color32::from_gray(8));
        gradient(
            paint,
            grip.shrink(1.),
            Color32::from_gray(67),
            Color32::from_gray(15),
        );
        label(
            paint,
            surface.point(x, 111.),
            name,
            (10. * surface.scale).max(8.),
            INK,
        );
    }
    label(
        ui.painter(),
        surface.point(60., 124.),
        "KEYLAB ESSENTIAL",
        (9.6 * surface.scale).max(7.),
        INK,
    );
    ui.painter()
        .rect_filled(surface.rect(111., 124., 15., 11.), 1., INK);
    label(
        ui.painter(),
        surface.point(111., 124.),
        "61",
        9. * surface.scale,
        Color32::BLACK,
    );
    label(
        ui.painter(),
        surface.point(24., 149.),
        "MIDI Ch",
        7. * surface.scale,
        INK,
    );
}

fn draw_knob(ui: &Ui, rect: Rect, value: f32) {
    let center = rect.center();
    let radius = rect.width() * 0.61 * 0.5;
    let paint = ui.painter();
    for step in 0..=10 {
        let angle = std::f32::consts::PI * (0.75 + step as f32 * 0.15);
        paint.circle_filled(
            center + Vec2::angled(angle) * radius * 1.36,
            0.7,
            Color32::from_gray(114),
        );
    }
    paint.circle_filled(
        center + vec2(1., 2.5),
        radius + 1.,
        Color32::from_black_alpha(50),
    );
    paint.circle_filled(center, radius, Color32::from_gray(8));
    paint.circle_filled(center - vec2(0., 1.), radius - 0.6, Color32::from_gray(35));
    paint.circle_stroke(
        center - vec2(0., 1.),
        radius - 0.7,
        Stroke::new(1.0_f32, Color32::from_gray(91)),
    );
    let direction = Vec2::angled(std::f32::consts::TAU * (value - 0.75));
    paint.line_segment(
        [
            center + direction * radius * 0.35,
            center + direction * radius * 0.92,
        ],
        Stroke::new(1.5_f32, INK),
    );
}

fn draw_fader(ui: &Ui, rail: Rect, value: f32) {
    let paint = ui.painter();
    let width = rail.width();
    paint.rect_filled(
        Rect::from_center_size(rail.center(), vec2(width * 0.15, rail.height())),
        2.,
        Color32::from_gray(5),
    );
    paint.vline(
        rail.center().x + width * 0.075 + 0.5,
        rail.y_range(),
        Stroke::new(1.0_f32, Color32::from_gray(69)),
    );
    for step in 0..=4 {
        paint.hline(
            rail.left()..=(rail.left() + width * 0.18),
            rail.top() + rail.height() * step as f32 / 4.,
            Stroke::new(1.0_f32, Color32::from_gray(116)),
        );
    }
    let center = egui::pos2(rail.center().x, rail.bottom() - value * rail.height());
    let cap = Rect::from_center_size(center, vec2(width * 0.94, width * 0.53));
    paint.rect_filled(
        cap.translate(vec2(0., 2.)).expand(1.),
        2.,
        Color32::from_black_alpha(45),
    );
    paint.rect_filled(cap, 2., Color32::from_gray(8));
    gradient(
        paint,
        cap.shrink(1.),
        Color32::from_gray(47),
        Color32::from_gray(9),
    );
    paint.hline(
        (cap.left() + 1.)..=(cap.right() - 1.),
        center.y,
        Stroke::new(2.0_f32, Color32::from_gray(243)),
    );
}

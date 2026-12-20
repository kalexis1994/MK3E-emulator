use super::{
    input_state::InputState,
    surface::{MINT, metal_cap},
};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use keylab61_lab::emulation::PanelButton;

#[derive(Default)]
pub(super) struct Encoder {
    position: i32,
    drag_remainder: f32,
    wheel_remainder: f32,
}

impl Encoder {
    pub fn show(&mut self, ui: &mut Ui, center: Pos2, radius: f32, inputs: &mut InputState) {
        let rect = Rect::from_center_size(center, Vec2::splat(radius * 2.));
        let response = ui
            .interact(rect, ui.id().with("encoder"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        // Preserve click/drag semantics for the stock UI and linked SMALL.
        let push = if inputs.preview_banks {
            response.is_pointer_button_down_on() && !response.dragged()
        } else {
            response.clicked()
        };
        if push {
            inputs.down.insert(PanelButton::Encoder);
        }
        if response.drag_started() {
            self.drag_remainder = 0.;
        }
        if response.dragged() {
            let delta = response.drag_delta();
            self.drag_remainder += delta.x - delta.y;
            inputs.detents = inputs
                .detents
                .saturating_add(consume_steps(&mut self.drag_remainder, 14.));
        }
        if response.hovered() {
            self.wheel_remainder += wheel_steps(ui);
            inputs.detents = inputs
                .detents
                .saturating_add(consume_steps(&mut self.wheel_remainder, 1.));
        }
        let large = radius > 30.;
        if large {
            for (direction, label) in [(-1, "−"), (1, "+")] {
                let pos = center + egui::vec2(direction as f32 * (radius + 29.), 0.);
                if ui
                    .put(
                        Rect::from_center_size(pos, Vec2::splat(33.)),
                        egui::Button::new(egui::RichText::new(label).size(18.))
                            .corner_radius(17.)
                            .fill(Color32::from_rgb(41, 55, 69)),
                    )
                    .clicked()
                {
                    inputs.detents = inputs.detents.saturating_add(direction);
                }
            }
        }
        let pressed =
            inputs.down.contains(&PanelButton::Encoder) || response.is_pointer_button_down_on();
        let paint = ui.painter();
        let turn = std::f32::consts::TAU / 32.;
        if large {
            paint.circle_filled(center, radius, Color32::from_rgb(8, 13, 19));
            for index in 0..32 {
                let direction = Vec2::angled((index - 8) as f32 * turn);
                let active = index == self.position;
                let color = if active {
                    MINT
                } else {
                    Color32::from_rgb(89, 106, 124)
                };
                paint.line_segment(
                    [
                        center + direction * radius * 0.87,
                        center + direction * radius * 0.95,
                    ],
                    Stroke::new(if active { 3.0_f32 } else { 1.5_f32 }, color),
                );
            }
        }
        let cap = if large { radius * 0.75 } else { radius * 0.89 };
        if response.hovered() || pressed {
            paint.circle_stroke(center, cap + 1., Stroke::new(2.0_f32, MINT));
        }
        metal_cap(
            paint,
            center,
            cap - if pressed { 1. } else { 0. },
            (self.position - 8) as f32 * turn,
            pressed,
        );
    }

    pub fn rotate(&mut self, detents: i8) {
        self.position = (self.position + i32::from(detents)).rem_euclid(32);
    }
}

fn consume_steps(remainder: &mut f32, threshold: f32) -> i8 {
    let steps = (*remainder / threshold).trunc().clamp(-16., 16.) as i8;
    *remainder -= f32::from(steps) * threshold;
    steps
}

pub(super) fn wheel_steps(ui: &Ui) -> f32 {
    ui.input(|input| {
        input
            .events
            .iter()
            .map(|event| match event {
                egui::Event::MouseWheel { unit, delta, .. } => match unit {
                    egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => delta.y,
                    egui::MouseWheelUnit::Point => delta.y / 36.,
                },
                _ => 0.,
            })
            .sum()
    })
}

//! One lamp color drives the bezel, the translucent insert and any printed legend.
use super::surface::MINT;
use crate::interface::theme::panel_font;
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};
use keylab61_lab::emulation::PanelButton::{self, *};

fn lamp(button: PanelButton, held: bool, hovered: bool) -> Color32 {
    match button {
        Play => {
            if held {
                Color32::from_rgb(118, 255, 193)
            } else {
                Color32::from_rgb(34, 232, 156)
            }
        }
        Record => {
            if held {
                Color32::from_rgb(255, 147, 173)
            } else {
                Color32::from_rgb(255, 80, 129)
            }
        }
        Loop => {
            if held {
                Color32::from_rgb(255, 224, 140)
            } else {
                Color32::from_rgb(255, 190, 72)
            }
        }
        _ if held => Color32::from_rgb(161, 255, 232),
        _ if hovered => MINT,
        Soft1 | Soft2 | Soft3 | Soft4 => Color32::from_rgb(142, 164, 173),
        _ => Color32::from_rgb(230, 238, 248),
    }
}

pub fn draw(
    paint: &Painter,
    rect: Rect,
    button: PanelButton,
    name: &str,
    held: bool,
    hovered: bool,
) {
    let light = lamp(button, held, hovered);
    if !matches!(button, Soft1 | Soft2 | Soft3 | Soft4) {
        let halo = if held {
            0.48
        } else if hovered {
            0.29
        } else {
            0.12
        };
        paint.rect_filled(rect.expand(2.2), 3.5, light.gamma_multiply(halo));
        paint.rect_filled(rect.expand(if held { 1.9 } else { 1.3 }), 3., light);
    }
    paint.rect_filled(rect, 3., Color32::from_gray(10));
    let face = rect
        .shrink(1.)
        .translate(vec2(0., if held { 0.5 } else { -0.7 }));
    let plastic = if held {
        Color32::from_rgb(16, 20, 27)
    } else if hovered {
        Color32::from_rgb(42, 54, 65)
    } else {
        Color32::from_rgb(23, 25, 30)
    };
    paint.rect_filled(face, 2., plastic);
    paint.hline(
        (face.left() + 2.)..=(face.right() - 2.),
        face.top() + 0.5,
        Stroke::new(1.0_f32, Color32::from_white_alpha(39)),
    );
    let center = face.center();
    let unit = face.height() * 0.22;
    match button {
        Record => {
            paint.circle_filled(center, unit, light);
        }
        Stop => {
            paint.rect_filled(
                Rect::from_center_size(center, vec2(unit, unit) * 1.7),
                0.7,
                light,
            );
        }
        Play | Rewind | Forward => triangles(paint, button, center, unit, light),
        Loop => loop_symbol(paint, center, unit, light),
        Metronome => metronome(paint, center, unit, light),
        Soft1 | Soft2 | Soft3 | Soft4 => insert(paint, face, light, held || hovered),
        _ => legend(paint, face, name, light),
    }
}

fn legend(paint: &Painter, face: Rect, name: &str, light: Color32) {
    let mut size = (face.height() * 0.62).clamp(7., 15.);
    let available = face.width() - 3.;
    let mut glyphs = paint.layout_no_wrap(name.into(), panel_font(size), light);
    while glyphs.size().x > available && size > 6.5 {
        size -= 0.5;
        glyphs = paint.layout_no_wrap(name.into(), panel_font(size), light);
    }
    let origin = face.center() - glyphs.size() * 0.5;
    paint.galley(origin, glyphs, light);
}

fn insert(paint: &Painter, face: Rect, light: Color32, active: bool) {
    let width = (face.width() * 0.52).min(face.height() * 1.9);
    let slit = Rect::from_center_size(
        face.center(),
        vec2(width, (face.height() * 0.115).clamp(1.4, 3.)),
    );
    if active {
        paint.rect_filled(slit.expand(2.5), 3., light.gamma_multiply(0.17));
    }
    paint.rect_filled(slit.expand(0.8), 2., Color32::from_gray(12));
    paint.rect_filled(slit, 1., light);
}

fn triangles(paint: &Painter, button: PanelButton, center: Pos2, unit: f32, light: Color32) {
    let direction = if button == Rewind { -1. } else { 1. };
    let count = if button == Play { 1 } else { 2 };
    for index in 0..count {
        let mid = center + vec2((index as f32 - (count - 1) as f32 / 2.) * unit * 1.65, 0.);
        let tip = unit * 0.78 * direction;
        paint.add(Shape::convex_polygon(
            vec![
                mid + vec2(-tip, -unit),
                mid + vec2(tip, 0.),
                mid + vec2(-tip, unit),
            ],
            light,
            Stroke::NONE,
        ));
    }
}

fn loop_symbol(paint: &Painter, center: Pos2, unit: f32, light: Color32) {
    let path = Rect::from_center_size(center, vec2(2.65, 1.55) * unit);
    paint.rect_stroke(
        path,
        2.,
        Stroke::new((unit * 0.32).max(1.), light),
        eframe::egui::StrokeKind::Middle,
    );
    let arrow = path.center_top();
    paint.add(Shape::convex_polygon(
        vec![
            arrow + vec2(-0.25, -0.6) * unit,
            arrow + vec2(0.6, 0.) * unit,
            arrow + vec2(-0.25, 0.6) * unit,
        ],
        light,
        Stroke::NONE,
    ));
}

fn metronome(paint: &Painter, center: Pos2, unit: f32, light: Color32) {
    let stroke = Stroke::new((unit * 0.33).max(1.), light);
    paint.add(Shape::closed_line(
        vec![
            center + vec2(-1., 1.) * unit,
            center + vec2(-0.3, -1.) * unit,
            center + vec2(0.1, -1.) * unit,
            center + vec2(0.7, 1.) * unit,
        ],
        stroke,
    ));
    paint.line_segment(
        [
            center + vec2(-0.2, 0.7) * unit,
            center + vec2(1.1, -1.1) * unit,
        ],
        stroke,
    );
}

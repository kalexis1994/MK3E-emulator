//! Panel geometry is measured in design units, with one scale for drawing and hit testing.
use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Vec2, vec2};

pub const WIDTH: f32 = 1320.;
pub const HEIGHT: f32 = 376.;
pub const INK: Color32 = Color32::from_rgb(208, 214, 223);
pub const MINT: Color32 = Color32::from_rgb(112, 228, 199);
pub const MUTED: Color32 = Color32::from_rgb(154, 173, 191);

#[derive(Clone, Copy)]
pub struct Surface {
    pub origin: Pos2,
    pub scale: f32,
}

impl Surface {
    pub fn fit(area: Rect) -> Self {
        let scale = (area.width() / WIDTH).min(area.height() / HEIGHT);
        Self {
            origin: area.center() - vec2(WIDTH, HEIGHT) * scale * 0.5,
            scale,
        }
    }
    pub fn point(self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }
    pub fn rect(self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_center_size(self.point(x, y), vec2(w, h) * self.scale)
    }
    pub fn shell(self, paint: &Painter) {
        let body = self.rect(WIDTH / 2., HEIGHT / 2., WIDTH, HEIGHT);
        let radius = 16. * self.scale;
        for (offset, spread, alpha) in [(9., 9., 12), (8., 5., 22), (6., 2., 48)] {
            paint.rect_filled(
                body.translate(vec2(0., offset)).expand(spread),
                radius + spread,
                Color32::from_black_alpha(alpha),
            );
        }
        paint.rect_filled(body.translate(vec2(0., 3.)), radius, Color32::from_gray(6));
        paint.rect_filled(body, radius, Color32::from_rgb(70, 75, 82));
        let inset = body.shrink(1.5);
        paint.rect_filled(inset, radius - 1., Color32::from_rgb(47, 47, 51));
        gradient(
            paint,
            inset.shrink2(vec2(radius, 0.)),
            Color32::from_rgb(59, 58, 63),
            Color32::from_rgb(24, 24, 27),
        );
        for (from, to) in [(225., 239.), (862., 868.)] {
            paint.line_segment(
                [self.point(from, 34.), self.point(to, 34.)],
                egui::Stroke::new(1.0_f32, Color32::from_gray(145)),
            );
        }
        for x in [239., 868.] {
            paint.line_segment(
                [self.point(x, 23.), self.point(x, 131.)],
                egui::Stroke::new(1.0_f32, Color32::from_gray(126)),
            );
        }
    }
}

pub fn gradient(paint: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    for (point, color) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.right_bottom(), bottom),
        (rect.left_bottom(), bottom),
    ] {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    paint.add(mesh);
}

pub fn label(paint: &Painter, pos: Pos2, text: &str, size: f32, color: Color32) {
    paint.text(
        pos,
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(size),
        color,
    );
}

/// Radial sectors give the brushed metal cap a fixed light source.
pub fn metal_cap(paint: &Painter, center: Pos2, radius: f32, angle: f32, pressed: bool) {
    let shadow = if pressed { 1. } else { radius * 0.11 };
    paint.circle_filled(
        center + vec2(shadow * 0.35, shadow),
        radius + 1.,
        Color32::from_black_alpha(80),
    );
    paint.circle_filled(center, radius, Color32::from_gray(8));
    let mut cap = Mesh::default();
    cap.colored_vertex(center, Color32::from_gray(239));
    for index in 0..=72 {
        let rad = index as f32 * std::f32::consts::TAU / 72.;
        let brightness = 214. + 32. * (rad * 4. - 0.5).cos() - 11. * rad.sin();
        cap.colored_vertex(
            center + Vec2::angled(rad) * (radius - 1.),
            Color32::from_gray(brightness as u8),
        );
        if index > 0 {
            cap.add_triangle(0, index, index + 1);
        }
    }
    paint.add(cap);
    paint.circle_stroke(
        center,
        radius - 1.,
        egui::Stroke::new(1.0_f32, Color32::from_white_alpha(100)),
    );
    let direction = Vec2::angled(angle);
    paint.line_segment(
        [
            center + direction * radius * 0.66,
            center + direction * radius * 0.91,
        ],
        egui::Stroke::new((radius * 0.065).max(1.3), Color32::from_gray(48)),
    );
}

use super::surface::{Surface, WIDTH, gradient};
use eframe::egui::{self, Color32, Pos2, Rect, Ui, vec2};

const WHITE_NOTES: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
const SHARPS: [(usize, f32); 5] = [(0, -0.11), (1, 0.11), (3, -0.15), (4, 0.), (5, 0.15)];
const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

fn keys(surface: Surface) -> Vec<(u8, Rect, bool)> {
    let mut keys = Vec::with_capacity(61);
    let width = (WIDTH - 64.) / 36.;
    for index in 0..36 {
        let note = (index / 7 * 12) as u8 + WHITE_NOTES[index % 7];
        keys.push((
            note,
            surface.rect(32. + (index as f32 + 0.5) * width, 266., width - 1., 216.),
            false,
        ));
    }
    for octave in 0..5 {
        for (white, offset) in SHARPS {
            let note = octave as u8 * 12 + WHITE_NOTES[white] + 1;
            let x = 32. + ((octave * 7 + white + 1) as f32 + offset) * width;
            keys.push((note, surface.rect(x, 227., width * 0.59, 138.), true));
        }
    }
    keys
}

pub fn show(ui: &mut Ui, surface: Surface, inputs: &mut super::input_state::InputState) {
    let area = surface.rect(WIDTH * 0.5, 266., WIDTH - 64., 216.);
    let response = ui.interact(area, ui.id().with("keybed"), egui::Sense::click_and_drag());
    let positions = keys(surface);
    let hovered = response
        .hover_pos()
        .or_else(|| response.interact_pointer_pos())
        .and_then(|point| note_at(&positions, point));
    let pressed = response.is_pointer_button_down_on()
        || (response.clicked() && ui.input(|i| i.pointer.primary_pressed()));
    if pressed
        && let Some(note) = hovered
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let rect = positions.iter().find(|entry| entry.0 == note).unwrap().1;
        let fraction = ((rect.bottom() - pointer.y) / rect.height()).clamp(0., 1.);
        inputs.key = Some((note, (25. + fraction * 290.) as u16));
    }
    if let Some(note) = hovered {
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!(
                "{}{}  ·  Strike near the front for more velocity",
                NAMES[note as usize % 12],
                note / 12 + 2
            ));
    }
    let paint = ui.painter();
    paint.rect_filled(area.expand(1.5), 2., Color32::from_gray(48));
    for (note, rect, black) in positions {
        let active = hovered == Some(note);
        let depression = if active && pressed {
            3. * surface.scale
        } else {
            0.
        };
        if black {
            let key = rect.translate(vec2(0., depression));
            paint.rect_filled(
                key.translate(vec2(2., 3.)),
                2.,
                Color32::from_black_alpha(64),
            );
            paint.rect_filled(key, 2., Color32::from_gray(11));
            let face = key.shrink2(vec2(2. * surface.scale, 0.));
            let edge = (face.height() * 0.08).max(3.);
            let top = face
                .shrink2(vec2(0., edge * 0.5))
                .translate(vec2(0., -edge * 0.5));
            gradient(
                paint,
                top,
                Color32::from_gray(33),
                if active {
                    Color32::from_rgb(40, 105, 108)
                } else {
                    Color32::from_rgb(20, 20, 25)
                },
            );
            gradient(
                paint,
                Rect::from_min_max(top.left_bottom(), face.right_bottom() - vec2(0., 2.)),
                Color32::from_gray(69),
                Color32::from_gray(23),
            );
            paint.vline(
                face.left(),
                top.y_range(),
                egui::Stroke::new(1.0_f32, Color32::from_white_alpha(40)),
            );
        } else {
            paint.rect_filled(rect, 2., Color32::from_gray(185));
            let mut face = rect;
            face.max.y -= 5. * surface.scale - depression;
            let bottom = match (active, pressed) {
                (true, true) => Color32::from_rgb(120, 223, 206),
                (true, false) => Color32::from_rgb(212, 246, 239),
                _ => Color32::from_rgb(252, 251, 250),
            };
            gradient(paint, face, Color32::from_rgb(223, 222, 225), bottom);
        }
    }
    let mut shade = area;
    shade.set_height(10. * surface.scale);
    gradient(
        paint,
        shade,
        Color32::from_black_alpha(64),
        Color32::TRANSPARENT,
    );
}

fn note_at(keys: &[(u8, Rect, bool)], point: Pos2) -> Option<u8> {
    keys.iter()
        .rev()
        .find(|(_, rect, _)| rect.contains(point))
        .map(|(note, _, _)| *note)
}

#[test]
fn chromatic_order_and_black_key_hit_priority() {
    let surface = Surface {
        origin: Pos2::ZERO,
        scale: 1.,
    };
    let positions = keys(surface);
    let mut notes: Vec<_> = positions.iter().map(|entry| entry.0).collect();
    notes.sort_unstable();
    assert_eq!(notes, (0..=60).collect::<Vec<_>>());
    assert_eq!(note_at(&positions, surface.point(62., 200.)), Some(1));
    assert_eq!(note_at(&positions, surface.point(62., 330.)), Some(0));
}

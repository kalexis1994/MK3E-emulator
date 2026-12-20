use super::{input_state::InputState, surface::Surface};
use eframe::egui::{self, Rect, Sense, Ui, vec2};
use keylab61_lab::emulation::PanelButton::{self, *};

const LEFT: [[(PanelButton, &str); 2]; 3] = [
    [(MidiChannel, "MIDI Ch"), (Bank, "Bank")],
    [(TransposeDown, "Trans −"), (TransposeUp, "Trans +")],
    [(OctaveDown, "Oct −"), (OctaveUp, "Oct +")],
];
const RIGHT: [[(PanelButton, &str); 2]; 3] = [
    [(Program, "Prog"), (Part, "Part")],
    [(Hold, "Hold"), (Chord, "Chord")],
    [(Scale, "Scale"), (Arp, "Arp")],
];
const TRANSPORT: [[(PanelButton, &str); 4]; 3] = [
    [
        (Save, "Save"),
        (Quantize, "Quant"),
        (Undo, "Undo"),
        (Redo, "Redo"),
    ],
    [
        (Loop, "Loop"),
        (Rewind, "Rewind"),
        (Forward, "Forward"),
        (Metronome, "Metro"),
    ],
    [
        (Stop, "Stop"),
        (Play, "Play"),
        (Record, "Record"),
        (Tap, "TAP"),
    ],
];

pub fn switches(ui: &mut Ui, surface: Surface, inputs: &mut InputState) {
    for (x, rows) in [(147., LEFT), (784., RIGHT)] {
        for (y, row) in [34., 88., 119.].into_iter().zip(rows) {
            for (col, (button, name)) in row.into_iter().enumerate() {
                let rect = surface.rect(x + 54. * col as f32, y, 46., 20.);
                switch(ui, rect, button, name, inputs);
            }
        }
    }
    for (y, row) in [34., 84., 118.].into_iter().zip(TRANSPORT) {
        for (col, (button, name)) in row.into_iter().enumerate() {
            let rect = surface.rect(
                474. + 41. * col as f32,
                y,
                35.,
                if y > 100. { 26. } else { 19. },
            );
            switch(ui, rect, button, name, inputs);
        }
    }
}

pub fn contextual(ui: &mut Ui, rect: Rect, inputs: &mut InputState) {
    let width = rect.width() / 4.;
    for (index, button) in [Soft1, Soft2, Soft3, Soft4].into_iter().enumerate() {
        let center = rect.left_center() + vec2(width * (index as f32 + 0.5), 0.);
        let key = Rect::from_center_size(center, vec2(width * 0.87, rect.height()));
        switch(ui, key, button, "Screen button", inputs);
    }
}

fn switch(ui: &mut Ui, rect: Rect, button: PanelButton, name: &str, inputs: &mut InputState) {
    let response = ui
        .interact(rect.expand(1.), ui.id().with(button), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(match button {
            Arp | Scale | Chord => format!("{name}   ·   Hold to edit"),
            _ => name.to_owned(),
        });
    let quick_tap = response.clicked() && ui.input(|input| input.pointer.primary_pressed());
    if response.is_pointer_button_down_on() || quick_tap {
        inputs.down.insert(button);
    }
    let held = inputs.down.contains(&button);
    super::backlight::draw(
        ui.painter(),
        rect,
        button,
        name,
        held,
        response.hovered(),
        inputs.lights.button(button).expect("illuminated switch"),
    );
}

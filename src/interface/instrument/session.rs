use super::surface::{MINT, MUTED};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Ui, pos2, vec2};
use keylab61_lab::{
    display::Framebuffer,
    emulation::{CustomFirmware, Instrument, PanelLights},
};

#[derive(Clone, Copy)]
pub(super) enum Session<'a> {
    Arturia(&'a Instrument),
    Custom(&'a CustomFirmware, &'a str),
    Native(&'a super::native_view::NativeView, PanelLights),
}

impl<'a> Session<'a> {
    pub fn display(self) -> (&'a Framebuffer, u64, PanelLights) {
        match self {
            Self::Arturia(guest) => (guest.display(), guest.frame_number(), *guest.lights()),
            Self::Custom(guest, _) => (guest.display(), guest.frame_number(), *guest.lights()),
            Self::Native(view, lights) => (view.terminal.display(), view.revision, lights),
        }
    }
}

pub(super) fn export_lcd(display: &Framebuffer) -> anyhow::Result<()> {
    if let Some(path) = rfd::FileDialog::new()
        .add_filter("LCD snapshot", &["png"])
        .set_file_name("display.png")
        .save_file()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        display.save_preview(&path)?;
    }
    Ok(())
}

#[derive(Default)]
pub struct Actions {
    pub restart: bool,
    pub power_cycle: bool,
    pub export: bool,
}

pub(super) fn session_controls(ui: &mut Ui, area: Rect, session: Session) -> Actions {
    let paint = ui.painter();
    let x = area.left();
    let top = area.top() + 6.;
    let spacing = (area.height() - 60.) / 5.;
    let text = |position: Pos2, align: Align2, value: &str, color: Color32| {
        paint.text(position, align, value, FontId::proportional(13.), color);
    };
    paint.circle_filled(pos2(x + 4., top), 3.5, MINT);
    text(
        pos2(x + 16., top),
        Align2::LEFT_CENTER,
        match session {
            Session::Arturia(guest) if guest.usb_descriptor().is_some() => {
                "Firmware   /   Virtual USB"
            }
            Session::Arturia(_) => "Firmware running",
            Session::Custom(..) => "Custom Rust   /   ARM",
            Session::Native(..) => "Native ARM   /   Virtual USB",
        },
        MINT,
    );
    let rows = match session {
        Session::Native(view, _) => [
            (
                "SMALL",
                if view.linked { "Linked" } else { "Waiting" }.into(),
            ),
            ("USB MIDI", "Channel 1".into()),
            ("Last event", view.last_midi.clone()),
            ("Pad lights", "Channel 10".into()),
        ],
        Session::Custom(guest, last) => [
            (
                "Interface",
                if guest.linked() {
                    "SMALL linked"
                } else if guest.standalone() {
                    "Standalone"
                } else {
                    "Waiting for host"
                }
                .to_owned(),
            ),
            ("LCD frame", format!("{:03}", guest.frame_number())),
            ("Last input", last.to_owned()),
            ("MIDI", "Off".to_owned()),
        ],
        Session::Arturia(instrument) => {
            let last_event = instrument
                .last_panel_event()
                .map(|event| {
                    format!(
                        "{:?}  0x{:02X}  {:+}",
                        event.action, event.control_id, event.value
                    )
                })
                .unwrap_or_else(|| "Idle".into());
            [
                (
                    "Elapsed",
                    format!("{:.1} s", instrument.elapsed_ms() as f64 / 1000.),
                ),
                ("LCD frame", format!("{:03}", instrument.frame_number())),
                ("Last input", last_event),
                (
                    "Serial MIDI",
                    instrument
                        .last_serial_output()
                        .map(|packet| {
                            packet
                                .bytes
                                .iter()
                                .take(6)
                                .map(|byte| format!("{byte:02X}"))
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_else(|| "Idle".into()),
                ),
            ]
        }
    };
    for (index, (name, value)) in rows.into_iter().enumerate() {
        let y = top + spacing * (index + 1) as f32;
        text(pos2(x, y), Align2::LEFT_CENTER, name, MUTED);
        paint.text(
            pos2(area.right(), y),
            Align2::RIGHT_CENTER,
            value,
            FontId::monospace(12.),
            Color32::from_gray(229),
        );
        paint.hline(
            area.x_range(),
            y + spacing * 0.48,
            egui::Stroke::new(1.0_f32, Color32::from_rgb(44, 55, 68)),
        );
    }
    let mut button = |offset: f32, name: &str, hint: &str| {
        let rect = Rect::from_min_size(
            pos2(x + offset, area.bottom() - 29.),
            vec2(area.width() * 0.32, 30.),
        );
        ui.put(
            rect,
            egui::Button::new(name)
                .corner_radius(5.)
                .fill(Color32::from_rgb(41, 55, 69)),
        )
        .on_hover_text(hint)
        .clicked()
    };
    Actions {
        power_cycle: button(
            0.,
            "Reboot",
            match session {
                Session::Arturia(_) => "Restart with saved virtual settings",
                Session::Custom(..) | Session::Native(..) => {
                    "Restart the custom firmware with default values"
                }
            },
        ),
        restart: button(
            area.width() * 0.34,
            "Reset",
            "Start a fresh session with erased virtual settings",
        ),
        export: button(
            area.width() * 0.68,
            "Save LCD…",
            "Export the current LCD as PNG",
        ),
    }
}

pub(super) fn shortcuts(ui: &Ui, area: Rect, session: Session) {
    let shortcuts: &[(&str, &str)] = match session {
        Session::Native(..) => &[
            ("Keys", "MIDI"),
            ("Pads", "LED test"),
            ("Left / Right", "Turn"),
            ("Enter", "Push"),
            ("1–4", "Soft keys"),
        ],
        Session::Custom(guest, _) if guest.linked() => &[
            ("Left / Right", "Turn"),
            ("Enter", "Push"),
            ("1-4", "Soft keys"),
            ("Hold 1-4", "Long press"),
            ("Esc", "Back"),
        ],
        Session::Custom(guest, _) if !guest.standalone() => {
            &[("RackForge", "SMALL > Link KeyLab"), ("B", "Standalone")]
        }
        Session::Custom(..) => &[
            ("Left / Right", "Turn"),
            ("Enter", "Edit / Save"),
            ("1 / Esc", "Home / Cancel"),
            ("2 / 3", "Prev / Next"),
            ("4", "Edit / Save"),
            ("P", "Home"),
            ("B", "Link mode"),
        ],
        Session::Arturia(_) => &[
            ("Left / Right", "Turn"),
            ("Enter", "Push"),
            ("1–4", "Screen keys"),
            ("Esc", "Back"),
            ("P", "Program"),
            ("Hold A", "Arp"),
            ("Hold C", "Chord"),
            ("Hold S", "Scale"),
        ],
    };
    let gap = ((area.width() - 794.) / 8.).clamp(6., 32.);
    let width = |text: &str| text.chars().count() as f32 * 6.7 + 13.;
    let total = shortcuts
        .iter()
        .map(|(key, title)| width(key) + width(title) + gap)
        .sum::<f32>()
        - gap;
    let mut x = area.center().x - total * 0.5;
    let y = area.bottom() - 16.;
    for (key, title) in shortcuts {
        let cap = Rect::from_center_size(pos2(x + width(key) * 0.5, y), vec2(width(key), 20.));
        ui.painter()
            .rect_filled(cap, 4., Color32::from_rgb(39, 51, 64));
        ui.painter().text(
            cap.center(),
            Align2::CENTER_CENTER,
            key,
            FontId::monospace(11.),
            Color32::from_gray(225),
        );
        ui.painter().text(
            pos2(cap.right() + 6., y),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(12.),
            MUTED,
        );
        x += width(key) + width(title) + gap;
    }
}

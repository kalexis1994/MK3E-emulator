use super::*;
use crate::interface::theme;
use egui::{Event, Key, Modifiers, Pos2, pos2, vec2};
use keylab61_lab::{
    emulation::{PanelAction::*, PanelButton},
    firmware::DEFAULT_PACKAGE,
};
use std::path::PathBuf;

fn pointer(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn native_tab_reports_mouse_notes_and_pad_feedback() -> Result<()> {
    let context = egui::Context::default();
    theme::install(&context);
    let mut view = CustomView::new()?;
    view.enable_native()?;
    let mut frame = |events| -> Result<(String, bool, u64)> {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1340., 810.))),
            events,
            focused: true,
            ..Default::default()
        };
        let _ = context.run(raw, |ctx| {
            let mut ws = crate::interface::Workspace::Custom;
            theme::header(ctx, &mut ws);
            view.show(ctx);
        });
        let native = view.native.as_ref().unwrap();
        let visible = native.terminal.lights()?.pads().iter().any(|c| c.1 != 0);
        Ok((native.last_midi.clone(), visible, native.revision))
    };
    let start = frame(vec![])?.2;
    let dial = pos2(697., 505.);
    assert_eq!(
        frame(vec![Event::PointerMoved(dial), pointer(dial, true)])?.2,
        start + 1
    );
    assert_eq!(frame(vec![])?.2, start + 1);
    assert_eq!(frame(vec![pointer(dial, false)])?.2, start + 2);
    assert_eq!(frame(vec![key(Key::Enter, true)])?.2, start + 3);
    assert_eq!(frame(vec![key(Key::Enter, false)])?.2, start + 4);
    let k = pos2(100., 702.);
    let pad = pos2(294., 442.);
    assert!(
        frame(vec![Event::PointerMoved(k), pointer(k, true)])?
            .0
            .starts_with("90 ")
    );
    assert!(frame(vec![pointer(k, false)])?.0.starts_with("80 "));
    assert!(frame(vec![Event::PointerMoved(pad), pointer(pad, true)])?.1);
    frame(vec![pointer(pad, false)])?;
    assert!(!frame(vec![])?.1);
    Ok(())
}

#[test]
fn mouse_and_keyboard_reach_the_original_arp_editor() -> Result<()> {
    let package = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let image = ApplicationImage::open(&package)?;
    let context = egui::Context::default();
    theme::install(&context);
    let mut view = InstrumentView::new(&image, &[Gesture::Wait { milliseconds: 3700 }])?;
    let home = view.instrument.display().clone();
    let frame = |view: &mut InstrumentView, events| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1340., 810.))),
            events,
            focused: true,
            ..Default::default()
        };
        let _ = context.run(input, |context| {
            let mut workspace = crate::interface::Workspace::Arturia;
            theme::header(context, &mut workspace);
            view.last_scan = Instant::now() - Duration::from_millis(100);
            view.show(context, &image);
        });
        assert_eq!(view.error, None);
    };
    let arp = pos2(844., 502.);
    let knob = pos2(1089., 219.);
    frame(&mut view, vec![]);
    frame(
        &mut view,
        vec![Event::PointerMoved(arp), pointer(arp, true)],
    );
    for _ in 0..8 {
        frame(&mut view, vec![]);
    }
    frame(&mut view, vec![pointer(arp, false)]);
    let first_page = view.instrument.display().clone();
    assert_ne!(home, first_page);
    frame(
        &mut view,
        vec![
            Event::PointerMoved(knob),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0., 1.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    assert_ne!(&first_page, view.instrument.display());
    frame(
        &mut view,
        vec![key(Key::ArrowLeft, true), key(Key::ArrowLeft, false)],
    );
    assert_eq!(&first_page, view.instrument.display());
    frame(&mut view, vec![pointer(knob, true), pointer(knob, false)]);
    frame(&mut view, vec![]);
    assert_ne!(&first_page, view.instrument.display());
    frame(
        &mut view,
        vec![key(Key::Escape, true), key(Key::Escape, false)],
    );
    frame(&mut view, vec![]);
    assert_eq!(&home, view.instrument.display());

    let events = view
        .instrument
        .take_panel_events()
        .into_iter()
        .map(|event| (event.action, event.control_id, event.value))
        .collect::<Vec<_>>();
    let arp = PanelButton::Arp as u8;
    let encoder = PanelButton::Encoder as u8;
    let back = PanelButton::Soft1 as u8;
    assert_eq!(
        events,
        [
            (Press, arp, 0),
            (Release, arp, 0),
            (Turn, 0x41, 1),
            (Turn, 0x41, 1),
            (Turn, 0x41, -1),
            (Turn, 0x41, -1),
            (Press, encoder, 0),
            (Release, encoder, 0),
            (Press, back, 0),
            (Release, back, 0),
        ]
    );
    // At the default window size, the miniature and enlarged controls
    // both feed the same electrical contacts.
    for (position, expected) in [
        (pos2(697., 505.), PanelButton::Encoder),
        (pos2(664., 467.), PanelButton::Soft1),
        (pos2(686., 467.), PanelButton::Soft2),
        (pos2(709., 467.), PanelButton::Soft3),
        (pos2(731., 467.), PanelButton::Soft4),
        (pos2(526., 324.), PanelButton::Soft1),
        (pos2(622., 324.), PanelButton::Soft2),
        (pos2(718., 324.), PanelButton::Soft3),
        (pos2(814., 324.), PanelButton::Soft4),
    ] {
        frame(
            &mut view,
            vec![Event::PointerMoved(position), pointer(position, true)],
        );
        frame(&mut view, vec![pointer(position, false)]);
        frame(&mut view, vec![]);
        let events = view.instrument.take_panel_events();
        assert_eq!(events.len(), 2, "{position:?} {expected:?} {events:?}");
        assert_eq!(events[0].action, Press);
        assert_eq!(events[1].action, Release);
        assert!(
            events
                .iter()
                .all(|event| event.control_id == expected as u8)
        );
    }
    frame(
        &mut view,
        vec![
            Event::PointerMoved(pos2(922., 419.)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0., 1.),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    let knob_events = view.instrument.take_panel_events();
    assert_eq!(knob_events.len(), 2);
    assert!(
        knob_events
            .iter()
            .all(|event| event.control_id == 0x42 && event.value == 1)
    );
    for (position, status) in [
        (pos2(100., 702.), 0x90),
        (pos2(294., 442.), 0x99),
        (pos2(922., 460.), 0xb0),
        (pos2(62., 425.), 0xe0),
    ] {
        view.instrument.take_serial_output();
        frame(
            &mut view,
            vec![Event::PointerMoved(position), pointer(position, true)],
        );
        frame(&mut view, vec![pointer(position, false)]);
        let emitted = view.instrument.take_serial_output();
        assert!(
            emitted
                .iter()
                .any(|transfer| transfer.bytes.contains(&status)),
            "{position:?} {emitted:?}"
        );
    }
    Ok(())
}

#[test]
fn switching_tabs_preserves_both_guests_and_routes_only_to_the_visible_panel() -> Result<()> {
    use crate::interface::Workspace;
    let package = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let image = ApplicationImage::open(&package)?;
    let mut stock = InstrumentView::new(&image, &[Gesture::Wait { milliseconds: 3700 }])?;
    let mut custom = CustomView::new()?;
    custom.guest.input([PanelButton::Bank], 0)?;
    let stock_home = stock.instrument.display().clone();
    let custom_home = custom.guest.display().clone();
    assert_ne!(stock_home, custom_home);
    let context = egui::Context::default();
    theme::install(&context);
    let mut workspace = Workspace::Arturia;
    let mut frame = |events: Vec<Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1340., 810.))),
            events,
            focused: true,
            ..Default::default()
        };
        let _ = context.run(input, |context| {
            theme::header(context, &mut workspace);
            match workspace {
                Workspace::Arturia => {
                    stock.resume();
                    stock.show(context, &image);
                }
                Workspace::Custom => custom.show(context),
                Workspace::Scene => panic!("Unexpected scene editor"),
            }
        });
        match workspace {
            Workspace::Arturia => stock.instrument.display().clone(),
            _ => custom.guest.display().clone(),
        }
    };
    let click = |pos| {
        vec![
            Event::PointerMoved(pos),
            pointer(pos, true),
            pointer(pos, false),
        ]
    };
    assert_eq!(frame(vec![]), stock_home);
    assert_eq!(frame(click(pos2(670., 26.))), custom_home);
    frame(vec![]);
    let octave = frame(click(pos2(718., 324.)));
    assert_ne!(octave, custom_home);
    frame(vec![]);
    let editing = frame(click(pos2(1089., 219.)));
    assert_ne!(editing, octave);
    frame(vec![]);
    let edited = frame(vec![
        key(Key::ArrowRight, true),
        key(Key::ArrowRight, false),
    ]);
    assert_ne!(editing, edited);
    assert_eq!(frame(click(pos2(562., 26.))), stock_home);
    frame(vec![]);
    assert_eq!(frame(click(pos2(670., 26.))), edited);
    frame(vec![]);
    assert_eq!(
        frame(vec![key(Key::Escape, true), key(Key::Escape, false)]),
        octave
    );
    Ok(())
}

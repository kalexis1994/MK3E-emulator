use anyhow::Result;
use keylab61_lab::{
    emulation::{Instrument, PanelButton::*},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn power_on() -> Result<Instrument> {
    let package = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PACKAGE));
    Instrument::power_on(&ApplicationImage::open(&package)?)
}

fn expect_screen(instrument: &Instrument, expected: &str) {
    assert_eq!(
        format!("{:x}", Sha256::digest(instrument.display().bytes())),
        expected,
        "Frame at {} ms",
        instrument.elapsed_ms()
    );
}

const PROGRAM_SCREEN: &str = "f5aa3c5cc4f14b752f4060e12a9eb640c748859eb0747bc05b1566bca961ecbe";

#[test]
fn stock_arp_editor_moves_focus_enters_edit_mode_and_changes_direction() -> Result<()> {
    let mut instrument = power_on()?;
    instrument.advance_scans(370)?;
    expect_screen(&instrument, PROGRAM_SCREEN);
    instrument.set_button(Arp, true)?;
    instrument.advance_scans(85)?;
    instrument.set_button(Arp, false)?;
    instrument.advance_scans(10)?;
    expect_screen(
        &instrument,
        "4ae6062434806595c4ae00002959da9b740883419d4a53bb0a34af370e10ad4c",
    );
    instrument.turn_encoder(1);
    instrument.advance_scans(12)?;
    expect_screen(
        &instrument,
        "1e8a70df3fc2b05080c7aee03cf45dbb0c3b2243bc3f5ed768855ca54501d9d4",
    );
    instrument.set_button(Encoder, true)?;
    instrument.advance_scans(8)?;
    instrument.set_button(Encoder, false)?;
    instrument.advance_scans(10)?;
    expect_screen(
        &instrument,
        "96ddb24ebdc70843acc421fe91a231b5c74182bc488cbec567daf25c4bfcb3c7",
    );
    instrument.turn_encoder(1);
    instrument.advance_scans(12)?;
    expect_screen(
        &instrument,
        "55f5d8ce96e24671cf2d42b0b7cb663bae5256d19c235f74cbee806286185a80",
    );
    instrument.set_button(Soft1, true)?;
    instrument.advance_scans(8)?;
    instrument.set_button(Soft1, false)?;
    instrument.advance_scans(10)?;
    expect_screen(&instrument, PROGRAM_SCREEN);
    Ok(())
}

#[test]
fn every_switch_reaches_both_firmware_handlers() -> Result<()> {
    use keylab61_lab::emulation::{Gesture, PanelAction};

    let mut instrument = power_on()?;
    instrument.advance_scans(370)?;
    assert!(instrument.take_panel_events().is_empty());

    for button in [
        MidiChannel,
        Bank,
        TransposeDown,
        TransposeUp,
        OctaveDown,
        OctaveUp,
        Program,
        Part,
        Arp,
        Chord,
        Scale,
        Hold,
        Save,
        Quantize,
        Undo,
        Redo,
        Loop,
        Rewind,
        Forward,
        Metronome,
        Stop,
        Play,
        Record,
        Tap,
        Soft1,
        Soft2,
        Soft3,
        Soft4,
        Encoder,
    ] {
        instrument.perform(Gesture::Press {
            button,
            milliseconds: 80,
        })?;
        let events = instrument.take_panel_events();
        assert_eq!(events.len(), 2, "{button:?} {events:?}");
        assert_eq!(events[0].action, PanelAction::Press);
        assert_eq!(events[1].action, PanelAction::Release);
        assert!(events.iter().all(|event| event.control_id == button as u8));
    }
    Ok(())
}

#[test]
fn simultaneous_buttons_can_share_scan_columns() -> Result<()> {
    use keylab61_lab::emulation::PanelAction;
    let mut instrument = power_on()?;
    instrument.advance_scans(370)?;
    // Seven contacts span at least two rows of the six-column matrix.
    let buttons = [Save, Quantize, Undo, Redo, Loop, Rewind, Forward];
    for (down, expected) in [(true, PanelAction::Press), (false, PanelAction::Release)] {
        for button in buttons {
            instrument.set_button(button, down)?;
        }
        instrument.advance_scans(10)?;
        let events = instrument.take_panel_events();
        assert_eq!(events.len(), buttons.len(), "{events:?}");
        for button in buttons {
            assert!(
                events
                    .iter()
                    .any(|event| event.action == expected && event.control_id == button as u8)
            );
        }
    }
    Ok(())
}

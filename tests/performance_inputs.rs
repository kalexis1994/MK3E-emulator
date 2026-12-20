use anyhow::Result;
use keylab61_lab::{
    emulation::{AnalogControl::*, Gesture, Instrument, PanelButton::*, Rgb},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

fn boot() -> Result<Instrument> {
    let package = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let mut instrument = Instrument::power_on(&ApplicationImage::open(&package)?)?;
    instrument.advance_scans(370)?;
    assert!(serial(&mut instrument).is_empty());
    Ok(instrument)
}

fn serial(instrument: &mut Instrument) -> Vec<u8> {
    instrument
        .take_serial_output()
        .into_iter()
        .flat_map(|packet| packet.bytes)
        .collect()
}

#[test]
fn native_midi_matches_stock_contact_samples() -> Result<()> {
    let mut reference = boot()?;
    let mut native = keylab61_lab::emulation::NativeTerminal::power_on()?;
    for travel_ms in [1, 2, 4, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50, 70, 100] {
        for key in [24, 25] {
            reference.set_key(key, true, u16::from(travel_ms) * 10)?;
            reference.advance_scans(2)?;
            native.set_key(key, true, travel_ms)?;
            let notes = native.midi_in()?;
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0][0], 9);
            assert_eq!(
                notes[0][1..],
                serial(&mut reference),
                "Key {key} at {travel_ms} ms"
            );
            reference.set_key(key, false, 0)?;
            reference.advance_scans(2)?;
            native.set_key(key, false, 0)?;
            let releases = native.midi_in()?;
            assert_eq!(releases.len(), 1);
            assert_eq!(releases[0][0], 8);
            assert_eq!(releases[0][1..], serial(&mut reference));
        }
    }
    Ok(())
}

#[test]
fn every_key_generates_a_distinct_note_and_matching_release() -> Result<()> {
    let mut keyboard = boot()?;
    for key in 0..61 {
        keyboard.set_key(key, true, 100)?;
        keyboard.advance_scans(2)?;
        keyboard.set_key(key, false, 0)?;
        keyboard.advance_scans(2)?;
        let velocity = if matches!(key % 12, 1 | 3 | 6 | 8 | 10) {
            74
        } else {
            88
        };
        assert_eq!(
            serial(&mut keyboard),
            [0x90, 36 + key, velocity, 0x80, 36 + key, 0],
            "Key {key}"
        );
    }
    keyboard.set_key(24, true, 40)?;
    keyboard.set_key(28, true, 300)?;
    keyboard.advance_scans(3)?;
    assert_eq!(serial(&mut keyboard), [0x90, 60, 115, 0x90, 64, 36]);
    keyboard.set_key(24, false, 0)?;
    keyboard.set_key(28, false, 0)?;
    keyboard.advance_scans(3)?;
    assert_eq!(serial(&mut keyboard), [0x80, 60, 0, 0x80, 64, 0]);
    assert!(keyboard.set_key(61, true, 60).is_err());
    Ok(())
}

#[test]
fn knob_channels_and_lights_follow_the_arturia_program() -> Result<()> {
    let mut keyboard = boot()?;
    for (index, cc) in [74, 71, 76, 77, 93, 18, 19, 16, 17].into_iter().enumerate() {
        let number = index as u8 + 1;
        keyboard.perform(Gesture::TurnKnob { number, steps: 3 })?;
        assert_eq!(serial(&mut keyboard), [176, cc, 1, 176, cc, 3, 176, cc, 5]);
        let input = keyboard.take_panel_events();
        assert_eq!(input.len(), 6);
        assert!(
            input
                .iter()
                .all(|event| event.control_id == 0x41 + number && event.value == 1)
        );
    }
    keyboard.perform(Gesture::TurnKnob {
        number: 9,
        steps: -1,
    })?;
    assert_eq!(serial(&mut keyboard), [176, 17, 4]);
    assert_eq!(keyboard.lights().button(Soft3), Some(Rgb(0, 0, 0)));
    keyboard.perform(Gesture::Press {
        button: Arp,
        milliseconds: 850,
    })?;
    assert_eq!(keyboard.lights().button(Soft3), Some(Rgb(63, 63, 63)));
    keyboard.perform(Gesture::Press {
        button: Soft4,
        milliseconds: 80,
    })?;
    assert_eq!(keyboard.lights().button(Soft3), Some(Rgb(15, 15, 15)));
    assert_eq!(keyboard.lights().button(Soft4), Some(Rgb(63, 63, 63)));
    Ok(())
}

#[test]
fn pad_contacts_drive_note_pressure_light_and_release() -> Result<()> {
    let mut keyboard = boot()?;
    for number in 1..=8 {
        let pad = number as usize - 1;
        let resting = keyboard.lights().pads()[pad];
        keyboard.set_analog(Pad(number), 3800)?;
        keyboard.advance_scans(24)?;
        let bytes = serial(&mut keyboard);
        assert_eq!(bytes.first(), Some(&0x99), "Pad {number}: {bytes:?}");
        let note = bytes[1];
        assert_eq!(note, [40, 41, 42, 43, 36, 37, 38, 39][pad]);
        assert!(
            bytes
                .chunks_exact(3)
                .any(|event| event[0] == 0xa9 && event[1] == note)
        );
        assert_ne!(keyboard.lights().pads()[pad], resting);
        keyboard.set_analog(Pad(number), 0)?;
        keyboard.advance_scans(28)?;
        assert!(serial(&mut keyboard).ends_with(&[0x89, note, 0]));
        assert_eq!(keyboard.lights().pads()[pad], resting);
    }
    Ok(())
}

#[test]
fn faders_wheels_and_sustain_drive_the_original_analog_filters() -> Result<()> {
    let mut keyboard = boot()?;
    for (index, cc) in [73, 75, 79, 72, 80, 81, 82, 83, 85].into_iter().enumerate() {
        keyboard.set_analog(Fader(index as u8 + 1), 1800)?;
        keyboard.advance_scans(44)?;
        let bytes = serial(&mut keyboard);
        assert!(!bytes.is_empty(), "Fader {}", index + 1);
        assert!(
            bytes.chunks_exact(3).all(|event| event[..2] == [176, cc]),
            "Fader {}: {bytes:?}",
            index + 1
        );
    }
    for (control, value, expected) in [
        (Pitch, 3500, [224, 127, 127]),
        (Pitch, 2048, [224, 0, 64]),
        (Modulation, 3000, [176, 1, 127]),
        (Sustain, 4095, [176, 64, 0]),
        (Sustain, 0, [176, 64, 127]),
    ] {
        keyboard.set_analog(control, value)?;
        keyboard.advance_scans(44)?;
        let bytes = serial(&mut keyboard);
        assert!(bytes.ends_with(&expected), "{control:?}: {bytes:?}");
    }
    Ok(())
}

#[test]
fn key_velocity_survives_a_timer_wrap_without_usb() -> Result<()> {
    let mut keyboard = boot()?;
    // 655 scans leave 36 timer ticks before the 16-bit counter rolls over.
    keyboard.advance_scans(655 - 370)?;
    keyboard.set_key(0, true, 100)?;
    keyboard.advance_scans(2)?;
    assert_eq!(serial(&mut keyboard), [0x90, 36, 88]);
    Ok(())
}

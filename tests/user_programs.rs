use anyhow::Result;
use keylab61_lab::{
    emulation::{
        AnalogControl, Gesture, HostMessage, Instrument, MidiCable, PanelButton, UserProgram,
    },
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

fn boot() -> Result<Instrument> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    Instrument::power_on(&ApplicationImage::open(&path)?)
}

fn packets(keyboard: &mut Instrument) -> Vec<[u8; 4]> {
    let mut packets = Vec::new();
    for transfer in keyboard
        .take_usb_transfers()
        .into_iter()
        .filter(|t| t.endpoint == 0x81)
    {
        for packet in transfer.bytes.chunks_exact(4) {
            packets.push(packet.try_into().unwrap());
        }
    }
    packets
}

#[test]
fn studio_assignments_survive_a_power_cycle() -> Result<()> {
    let mut keyboard = boot()?;
    let gestures: Vec<Gesture> =
        serde_json::from_str(include_str!("../examples/user-program.json"))?;
    let mut output = Vec::new();
    for gesture in gestures {
        if matches!(gesture, Gesture::PowerCycle) {
            output.clear();
        }
        keyboard.perform(gesture)?;
        output.extend(packets(&mut keyboard));
    }
    assert_eq!(
        &output[..5],
        &[
            [4, 240, 0, 32],
            [4, 107, 127, 66],
            [4, 33, 17, 64],
            [4, 2, 0, 2],
            [5, 247, 0, 0]
        ]
    );
    assert_eq!(output[5], [11, 176, 20, 65]);
    assert_eq!(output[6], [11, 176, 21, 1]);
    assert!(output.iter().any(|p| p[..3] == [11, 176, 30]));
    assert!(output.contains(&[9, 159, 60, 127]));
    assert!(output.contains(&[8, 143, 60, 0]));
    Ok(())
}

#[test]
fn replacing_one_record_preserves_the_other_half_of_each_page() -> Result<()> {
    let mut keyboard = boot()?;
    keyboard.advance_scans(370)?;
    for (index, slot) in [1, 2, 3, 4, 5, 6, 1, 3, 5].into_iter().enumerate() {
        let encoder_cc = if index < 6 && slot % 2 == 1 {
            99
        } else {
            40 + slot
        };
        let program: UserProgram = serde_json::from_value(serde_json::json!({
            "slot":slot,"name":format!("User {slot}"),"encoder_cc":encoder_cc
        }))?;
        keyboard.store_user_program(&program)?;
    }
    assert_eq!(
        keyboard.take_erased_pages(),
        [
            0x0803_d800,
            0x0803_d800,
            0x0803_d000,
            0x0803_d000,
            0x0803_c800,
            0x0803_c800,
            0x0803_d800,
            0x0803_d000,
            0x0803_c800
        ]
    );
    for invalid in [
        r#"{"slot":0,"name":"Invalid"}"#,
        r#"{"slot":7,"name":"Invalid"}"#,
        r#"{"slot":1,"name":"Bad CC","encoder_cc":128}"#,
        r#"{"slot":1,"name":"Bad channel","pad_channel":0}"#,
        r#"{"slot":1,"name":"Name too long for the record"}"#,
    ] {
        assert!(
            keyboard
                .store_user_program(&serde_json::from_str(invalid)?)
                .is_err()
        );
    }
    assert!(keyboard.take_erased_pages().is_empty());
    keyboard.connect_usb()?;
    for slot in 1..=6 {
        keyboard.perform(Gesture::Usb {
            cable: MidiCable::Midi,
            message: HostMessage::UserProgram { slot },
        })?;
        keyboard.perform(Gesture::Turn { detents: 1 })?;
        let output = packets(&mut keyboard);
        assert!(
            output.contains(&[11, 176, 40 + slot, 65]),
            "Slot {slot}: {output:?}"
        );
    }
    Ok(())
}

#[test]
fn custom_assignments_cover_both_pad_banks_and_every_control_strip() -> Result<()> {
    let mut keyboard = boot()?;
    let gestures: Vec<Gesture> =
        serde_json::from_str(include_str!("../examples/user-program.json"))?;
    for gesture in gestures
        .into_iter()
        .take_while(|g| !matches!(g, Gesture::PowerCycle))
    {
        keyboard.perform(gesture)?;
    }
    packets(&mut keyboard);
    for number in 1..=9 {
        keyboard.perform(Gesture::TurnKnob { number, steps: 1 })?;
        assert!(packets(&mut keyboard).contains(&[11, 176, 20 + number, 1]));
        keyboard.set_analog(AnalogControl::Fader(number), 4095)?;
        keyboard.advance_scans(35)?;
        let changes = packets(&mut keyboard);
        assert!(
            changes.contains(&[11, 176, 29 + number, 127]),
            "Fader {number}: {changes:?}"
        );
    }
    for bank_offset in [0, 8] {
        if bank_offset != 0 {
            keyboard.perform(Gesture::Press {
                button: PanelButton::Bank,
                milliseconds: 100,
            })?;
        }
        for pad in 1..=8 {
            let note = if pad <= 4 { 59 + pad } else { 51 + pad } + bank_offset;
            keyboard.set_analog(AnalogControl::Pad(pad), 3800)?;
            keyboard.advance_scans(20)?;
            keyboard.set_analog(AnalogControl::Pad(pad), 0)?;
            keyboard.advance_scans(25)?;
            let notes = packets(&mut keyboard);
            assert!(
                notes.contains(&[9, 159, note, 127]),
                "Pad {pad}, bank offset {bank_offset}: {notes:?}"
            );
            assert!(notes.contains(&[8, 143, note, 0]));
        }
    }
    keyboard.perform(Gesture::Usb {
        cable: MidiCable::Midi,
        message: HostMessage::ArturiaProgram,
    })?;
    keyboard.perform(Gesture::TurnKnob {
        number: 1,
        steps: 1,
    })?;
    assert!(
        packets(&mut keyboard)
            .iter()
            .any(|p| p[..3] == [11, 176, 74])
    );
    Ok(())
}

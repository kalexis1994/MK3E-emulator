//! Offline comparisons against the attached Essential 61 mk3, firmware 1.2.1.
//! No test opens MIDI ports. See docs/hardware-validation.md for scope.
use anyhow::Result;
use keylab61_lab::{
    emulation::{Gesture, HostMessage, Instrument, MidiCable, UsbTransfer},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
struct UsbReference {
    device: [u8; 18],
    configuration: Vec<u8>,
    ports: [String; 8],
    identity: Vec<u8>,
}

#[derive(Deserialize)]
struct ObservedMessage {
    microseconds: u64,
    bytes: [u8; 3],
}

fn boot() -> Result<Instrument> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    Instrument::power_on(&ApplicationImage::open(&path)?)
}

fn response_bytes(transfers: Vec<UsbTransfer>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for transfer in transfers.into_iter().filter(|p| p.endpoint == 0x81) {
        for packet in transfer.bytes.chunks_exact(4) {
            let count = match packet[0] {
                4 | 7 => 3,
                5 => 1,
                6 => 2,
                _ => panic!("Unexpected SysEx packet {packet:?}"),
            };
            bytes.extend_from_slice(&packet[1..=count]);
        }
    }
    bytes
}

#[test]
fn descriptors_and_identity_match_the_physical_unit() -> Result<()> {
    let reference: UsbReference = serde_json::from_str(include_str!("fixtures/physical-usb.json"))?;
    let mut keyboard = boot()?;
    keyboard.advance_scans(370)?;
    keyboard.connect_usb()?;
    assert_eq!(keyboard.usb_descriptor(), Some(reference.device));
    assert_eq!(keyboard.usb_configuration(), reference.configuration);
    let names: Vec<_> = keyboard
        .midi_ports()
        .iter()
        .flat_map(|port| [port.host_to_device.as_str(), port.device_to_host.as_str()])
        .collect();
    assert_eq!(names, reference.ports);
    keyboard.perform(Gesture::Usb {
        cable: MidiCable::Midi,
        message: HostMessage::Identity,
    })?;
    assert_eq!(
        response_bytes(keyboard.take_usb_transfers()),
        reference.identity
    );
    Ok(())
}

fn actual_panel_messages(script: &str) -> Result<Vec<[u8; 3]>> {
    let mut keyboard = boot()?;
    let gestures: Vec<Gesture> = serde_json::from_str(script)?;
    let mut messages = Vec::new();
    for action in gestures {
        let selecting_program = matches!(action, Gesture::Usb { .. });
        keyboard.perform(action)?;
        if selecting_program {
            keyboard.take_usb_transfers();
            continue;
        }
        for transfer in keyboard.take_usb_transfers() {
            assert_eq!(transfer.endpoint, 0x81);
            for packet in transfer.bytes.chunks_exact(4) {
                assert_eq!(packet[0], packet[1] >> 4, "Expected cable zero voice data");
                messages.push([packet[1], packet[2], packet[3]]);
            }
        }
    }
    Ok(messages)
}

fn values(events: &[[u8; 3]], status: u8, id: u8) -> Vec<u8> {
    events
        .iter()
        .filter(|msg| msg[..2] == [status, id])
        .map(|msg| msg[2])
        .collect()
}

fn note_edges(events: &[[u8; 3]]) -> Vec<(u8, u8)> {
    events
        .iter()
        .filter(|msg| matches!(msg[0] >> 4, 8 | 9))
        .map(|&[status, note, velocity]| {
            assert_eq!(velocity > 0, status >> 4 == 9);
            (status, note)
        })
        .collect()
}

fn fader_sweep(events: &[[u8; 3]]) -> (u8, u8) {
    let sweep = values(events, 0xb0, 73);
    let peak = sweep
        .iter()
        .position(|v| *v == 127)
        .expect("Full-scale fader");
    assert!(peak > 0 && sweep[..=peak].is_sorted());
    assert!(sweep[peak..].windows(2).all(|pair| pair[0] >= pair[1]));
    (sweep[peak], *sweep.last().unwrap())
}

#[test]
fn arturia_program_reproduces_the_captured_control_sequence() -> Result<()> {
    let capture: Vec<ObservedMessage> =
        serde_json::from_str(include_str!("fixtures/arturia-program.json"))?;
    assert!(capture.is_sorted_by_key(|m| m.microseconds));
    let reference: Vec<_> = capture.into_iter().map(|m| m.bytes).collect();
    let actual = actual_panel_messages(include_str!("../examples/physical-panel.json"))?;
    assert_eq!(note_edges(&actual), note_edges(&reference));
    for cc in [74, 114] {
        assert_eq!(
            values(&actual, 0xb0, cc),
            values(&reference, 0xb0, cc),
            "CC {cc}"
        );
    }
    assert_eq!(fader_sweep(&actual), fader_sweep(&reference));
    let physical_pressure = values(&reference, 0xa9, 36);
    let virtual_pressure = values(&actual, 0xa9, 36);
    assert_eq!(virtual_pressure[..7], physical_pressure[..7]);
    assert_eq!(virtual_pressure.last(), Some(&0));
    Ok(())
}

#[test]
fn held_chord_matches_physical_attack_intervals_and_gate() -> Result<()> {
    let capture: Vec<ObservedMessage> =
        serde_json::from_str(include_str!("fixtures/arturia-arp.json"))?;
    let gestures: Vec<Gesture> =
        serde_json::from_str(include_str!("../examples/physical-arp.json"))?;
    let mut keyboard = boot()?;
    let mut notes = Vec::new();
    for action in gestures {
        keyboard.perform(action)?;
        for transfer in keyboard.take_usb_transfers() {
            assert_eq!(transfer.endpoint, 0x81);
            for packet in transfer.bytes.chunks_exact(4) {
                assert!(matches!(packet[0], 8 | 9));
                notes.push(ObservedMessage {
                    microseconds: u64::from(transfer.scan)
                        * u64::from(keylab61_lab::emulation::SCAN_INTERVAL_MS)
                        * 1000,
                    bytes: [packet[1], packet[2], packet[3]],
                });
            }
        }
    }
    assert_eq!(notes.len(), capture.len());
    for (actual, reference) in notes.iter().zip(&capture) {
        assert_eq!(
            actual.microseconds - notes[0].microseconds,
            reference.microseconds - capture[0].microseconds
        );
        assert_eq!(actual.bytes[..2], reference.bytes[..2]);
        if reference.bytes[0] == 0x80 {
            assert_eq!(actual.bytes[2], reference.bytes[2]);
        } else {
            assert!(actual.bytes[2] > 0);
        }
    }
    Ok(())
}

fn fader_extremes(events: &[[u8; 3]]) -> Vec<u8> {
    let mut extremes = values(events, 0xb0, 73);
    extremes.retain(|&value| value == 0 || value == 127);
    extremes.dedup();
    extremes
}

#[test]
fn custom_slot_reproduces_the_observed_pad_channel_and_encoder_format() -> Result<()> {
    let capture: Vec<ObservedMessage> =
        serde_json::from_str(include_str!("fixtures/custom-program.json"))?;
    let reference: Vec<_> = capture.into_iter().map(|m| m.bytes).collect();
    let actual = actual_panel_messages(include_str!("../examples/custom-panel.json"))?;
    assert_eq!(note_edges(&actual), note_edges(&reference));
    for cc in [74, 114] {
        assert_eq!(
            values(&actual, 0xb0, cc),
            values(&reference, 0xb0, cc),
            "CC {cc}"
        );
    }
    let pressure = values(&reference, 0xaf, 40);
    assert_eq!(&values(&actual, 0xaf, 40)[..6], &pressure[..6]);
    assert_eq!(fader_extremes(&actual), fader_extremes(&reference));
    Ok(())
}

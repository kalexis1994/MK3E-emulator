use anyhow::Result;
use keylab61_lab::{
    emulation::{Gesture, HostMessage, Instrument, MidiCable, PanelButton, Rgb},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

fn boot() -> Result<Instrument> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    Instrument::power_on(&ApplicationImage::open(&path)?)
}

#[test]
fn usb_identity_daw_echo_lights_and_performance_feedback() -> Result<()> {
    let mut keyboard = boot()?;
    let session: Vec<Gesture> = serde_json::from_str(include_str!("../examples/virtual-usb.json"))?;
    let mut input = Vec::new();
    for gesture in session {
        keyboard.perform(gesture)?;
        input.extend(
            keyboard
                .take_usb_transfers()
                .into_iter()
                .filter(|packet| packet.endpoint == 0x81)
                .flat_map(|packet| packet.bytes),
        );
    }
    let descriptor = keyboard.usb_descriptor().unwrap();
    assert_eq!(descriptor[8..12], [0x75, 0x1c, 0x8c, 2]);
    assert_eq!(
        keyboard.lights().button(PanelButton::Soft1),
        Some(Rgb(0, 63, 55))
    );
    assert_eq!(
        keyboard.lights().button(PanelButton::Soft2),
        Some(Rgb(63, 33, 0))
    );
    assert_eq!(
        input,
        [
            4, 240, 126, 127, 4, 6, 2, 0, 4, 32, 107, 2, 4, 0, 5, 116, 4, 111, 1, 2, 6, 1, 247, 0,
            4, 240, 0, 32, 4, 107, 127, 66, 4, 33, 17, 64, 4, 2, 0, 1, 5, 247, 0, 0, 11, 176, 45,
            127, 11, 176, 45, 0, 11, 176, 116, 65, 11, 176, 20, 127, 11, 176, 20, 0, 9, 144, 60,
            88, 8, 128, 60, 0
        ]
    );
    let display = keyboard.display().clone();
    keyboard.perform(Gesture::Usb {
        cable: MidiCable::Midi,
        message: HostMessage::Body {
            first: "A".repeat(18),
            second: "B".repeat(18),
        },
    })?;
    let transfers = keyboard.take_usb_transfers();
    assert_eq!(
        transfers
            .iter()
            .filter(|packet| packet.endpoint == 2)
            .count(),
        2
    );
    assert_ne!(&display, keyboard.display());
    assert!(
        keyboard
            .send_usb(
                MidiCable::Midi,
                &HostMessage::Light {
                    id: 36,
                    rgb: [0, 0, 0]
                }
            )
            .is_err()
    );
    assert!(
        keyboard
            .send_usb(
                MidiCable::Midi,
                &HostMessage::Header {
                    text: "A".repeat(19)
                }
            )
            .is_err()
    );
    Ok(())
}

#[test]
fn cable_names_and_routes_come_from_the_guest() -> Result<()> {
    let mut keyboard = boot()?;
    let session: Vec<Gesture> = serde_json::from_str(include_str!("../examples/usb-ports.json"))?;
    let mut replies = Vec::new();
    let mut serial = Vec::new();
    for gesture in session {
        keyboard.perform(gesture.clone())?;
        if let Gesture::Usb { cable, message } = gesture {
            let packets = keyboard.take_usb_transfers();
            assert!(
                packets[0]
                    .bytes
                    .chunks_exact(4)
                    .all(|event| event[0] >> 4 == cable as u8)
            );
            let bytes: Vec<_> = keyboard
                .take_serial_output()
                .into_iter()
                .flat_map(|packet| packet.bytes)
                .collect();
            if !bytes.is_empty() {
                serial.push((cable as u8, bytes));
            }
            for packet in packets.iter().filter(|packet| packet.endpoint == 0x81) {
                assert!(packet.bytes.chunks_exact(4).all(|event| event[0] >> 4 == 0));
                let request = match message {
                    HostMessage::Identity => "identity",
                    HostMessage::DawProgram => "program",
                    _ => panic!("Unexpected USB reply to {message:?}"),
                };
                replies.push((cable as u8, request));
            }
        }
    }
    let ports = keyboard.midi_ports();
    assert_eq!(ports.len(), 4);
    for (index, suffix) in ["MIDI", "DINTHRU", "MCU/HUI", "ALV"].iter().enumerate() {
        let port = &ports[index];
        assert_eq!(port.cable, index as u8);
        assert_eq!(port.host_to_device, format!("KL Essential 61 mk3 {suffix}"));
        assert_eq!(port.device_to_host, port.host_to_device);
    }
    assert_eq!(serial, [(1, vec![0x90, 60, 100]), (1, vec![0x80, 60, 0])]);
    assert_eq!(replies, [(0, "identity"), (3, "program")]);
    Ok(())
}

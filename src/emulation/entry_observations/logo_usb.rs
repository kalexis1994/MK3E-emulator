//! Exercise the original application on both sides of the physical logo trial.
use crate::{
    emulation::{Gesture, HostMessage, Instrument, MidiCable},
    firmware::{ApplicationImage, package_audit::logo_control_image},
};
use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};

fn identity_response(keyboard: &mut Instrument) -> Result<Vec<u8>> {
    keyboard.perform(Gesture::Usb {
        cable: MidiCable::Midi,
        message: HostMessage::Identity,
    })?;
    let mut bytes = Vec::new();
    for transfer in keyboard
        .take_usb_transfers()
        .into_iter()
        .filter(|t| t.endpoint == 0x81)
    {
        ensure!(
            transfer.bytes.len().is_multiple_of(4),
            "Partial USB MIDI packet"
        );
        for packet in transfer.bytes.chunks_exact(4) {
            let count = match packet[0] {
                4 | 7 => 3,
                5 => 1,
                6 => 2,
                _ => bail!("Unexpected identity packet on virtual MIDI input"),
            };
            bytes.extend_from_slice(&packet[1..=count]);
        }
    }
    Ok(bytes)
}

fn enumerate(keyboard: &mut Instrument) -> Result<Value> {
    keyboard.advance_scans(370)?;
    keyboard.connect_usb()?;
    let ports: Vec<_> = keyboard
        .midi_ports()
        .iter()
        .flat_map(|p| [p.host_to_device.as_str(), p.device_to_host.as_str()])
        .collect();
    let mut usb = json!({
        "device":keyboard.usb_descriptor(),
        "configuration":keyboard.usb_configuration(),
        "ports":ports,
    });
    usb["identity"] = json!(identity_response(keyboard)?);
    Ok(usb)
}

pub(super) fn compare(image: &ApplicationImage) -> Result<Value> {
    let report = compare_display_usb(image, &logo_control_image(image)?)?;
    ensure!(
        report["initial_display_bytes_changed"] == 99,
        "Missing initial display difference"
    );
    Ok(report)
}

pub(crate) fn compare_display_usb(
    image: &ApplicationImage,
    candidate_image: &ApplicationImage,
) -> Result<Value> {
    let mut original = Instrument::power_on(image)?;
    let mut trial = Instrument::power_on(candidate_image)?;
    let changed = original
        .display()
        .bytes()
        .iter()
        .zip(trial.display().bytes())
        .filter(|(a, b)| a != b)
        .count();
    ensure!(
        (1..=128).contains(&changed),
        "Unexpected initial display difference"
    );
    let physical: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/physical-usb.json"))?;
    let baseline = enumerate(&mut original)?;
    let candidate = enumerate(&mut trial)?;
    ensure!(
        baseline == physical,
        "Stock response differs from normal USB capture"
    );
    ensure!(
        candidate == baseline,
        "Logo trial changed application USB behavior"
    );
    Ok(json!({
        "initial_display_bytes_changed":changed,
        "same_display_after_identity":original.display().bytes() == trial.display().bytes(),
        "both_match_normal_usb_reference":true,
        "identity_reply":candidate["identity"],
        "configuration_bytes":trial.usb_configuration().len(),
        "loader_executed":false, "physical_trial_entry":null
    }))
}

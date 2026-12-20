use anyhow::{Result, ensure};
use keylab61_lab::{
    emulation::{
        EncoderRejection, Gesture, Instrument, MidiPort, PanelEvent, Rgb, SerialTransfer,
        UsbTransfer,
    },
    firmware::ApplicationImage,
};
use serde::Serialize;
use std::{fs, path::Path};

pub fn load(path: &Path) -> Result<Vec<Gesture>> {
    let gestures: Vec<Gesture> = serde_json::from_slice(&fs::read(path)?)?;
    ensure!(gestures.len() <= 512, "Maximum 512 gestures per replay");
    Ok(gestures)
}

#[derive(Serialize)]
struct Snapshot {
    #[serde(skip_serializing_if = "Option::is_none")]
    midi_ports: Option<Vec<MidiPort>>,
    file: String,
    elapsed_ms: u64,
    frame_number: u64,
    gesture: Option<Gesture>,
    firmware_events: Vec<PanelEvent>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    encoder_rejections: Vec<EncoderRejection>,
    erased_flash_pages: Vec<u32>,
    lights_rgb: Vec<Rgb>,
    usb_descriptor: Option<[u8; 18]>,
    usb_midi: Vec<UsbTransfer>,
    serial_midi: Vec<SerialTransfer>,
}

pub fn capture(image: &ApplicationImage, path: &Path, output: &Path) -> Result<()> {
    let gestures = load(path)?;
    let mut instrument = Instrument::power_on(image)?;
    fs::create_dir_all(output)?;
    let mut snapshots = Vec::new();
    for (index, gesture) in std::iter::once(None)
        .chain(gestures.into_iter().map(Some))
        .enumerate()
    {
        if let Some(action) = gesture.clone() {
            instrument.perform(action)?;
        }
        let file = format!("panel-{index:03}.png");
        instrument.display().save_preview(&output.join(&file))?;
        let connected = matches!(gesture, Some(Gesture::ConnectUsb));
        snapshots.push(Snapshot {
            midi_ports: connected.then(|| instrument.midi_ports().to_vec()),
            file,
            elapsed_ms: instrument.elapsed_ms(),
            frame_number: instrument.frame_number(),
            gesture,
            firmware_events: instrument.take_panel_events(),
            usb_descriptor: instrument.usb_descriptor(),
            usb_midi: instrument.take_usb_transfers(),
            serial_midi: instrument.take_serial_output(),
            encoder_rejections: instrument.take_encoder_rejections(),
            erased_flash_pages: instrument.take_erased_pages(),
            lights_rgb: instrument.lights().colors().to_vec(),
        });
    }
    crate::output_files::write_json(output, "replay.json", &snapshots)?;
    println!(
        "Saved {} panel snapshots in {}",
        snapshots.len(),
        output.display()
    );
    Ok(())
}

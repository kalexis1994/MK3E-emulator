use anyhow::{Result, ensure};
use keylab61_lab::{
    emulation::{Gesture, Instrument, PanelEvent},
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
    file: String,
    elapsed_ms: u64,
    frame_number: u64,
    gesture: Option<Gesture>,
    firmware_events: Vec<PanelEvent>,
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
        if let Some(action) = gesture {
            instrument.perform(action)?;
        }
        let file = format!("panel-{index:03}.png");
        instrument.display().save_preview(&output.join(&file))?;
        snapshots.push(Snapshot {
            file,
            elapsed_ms: instrument.elapsed_ms(),
            frame_number: instrument.frame_number(),
            gesture,
            firmware_events: instrument.take_panel_events(),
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

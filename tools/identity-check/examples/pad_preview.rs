//! Owner-coordinated visual comparison on stock DAW Program only.
use midir::{MidiOutput, MidiOutputConnection};
use std::{error::Error, thread::sleep, time::Duration};

#[path = "../../../entry-probe/src/pattern.rs"]
mod pattern;

const MAIN: &str = "KL Essential 61 mk3 MIDI";
const SESSION: [u8; 12] = [0xf0, 0, 0x20, 0x6b, 0x7f, 0x42, 2, 15, 64, 90, 0, 0xf7];

fn preview(connection: &mut MidiOutputConnection) -> Result<(), Box<dyn Error>> {
    let mut start = SESSION;
    start[10] = 1;
    connection.send(&start)?;
    sleep(Duration::from_millis(350));
    for _ in 0..2 {
        for step in 0..pattern::STEPS.len() {
            for (pad, [r, g, b]) in pattern::colors(step).into_iter().enumerate() {
                connection.send(&[
                    0xf0,
                    0,
                    0x20,
                    0x6b,
                    0x7f,
                    0x42,
                    4,
                    1,
                    0x16,
                    28 + pad as u8,
                    r,
                    g,
                    b,
                    0xf7,
                ])?;
                sleep(Duration::from_millis(18));
            }
            sleep(Duration::from_millis(1550));
        }
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().skip(1).collect::<Vec<_>>() != ["--preview-stock-pads"] {
        return Err(
            "Requires explicit --preview-stock-pads in a coordinated DAW Program session".into(),
        );
    }
    let output = MidiOutput::new("KeyLab stock pad preview")?;
    let ports: Vec<_> = output
        .ports()
        .into_iter()
        .filter(|p| output.port_name(p).is_ok_and(|name| name == MAIN))
        .collect();
    let [port] = ports.as_slice() else {
        return Err("Expected exactly one KeyLab main output".into());
    };
    let mut connection = output.connect(port, "Pad preview")?;
    let result = preview(&mut connection);
    let release = connection.send(&SESSION);
    sleep(Duration::from_millis(150));
    result?;
    release?;
    println!("Sent two pad sequences and closed the DAW session.");
    Ok(())
}

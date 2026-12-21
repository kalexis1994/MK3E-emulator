//! Identity and passive capture probe. With no argument it only lists MIDI port names.
//! No program, DAW, display, light or memory commands are sent.
use midir::{Ignore, MidiInput, MidiOutput};
use std::{error::Error, sync::mpsc, time::Duration};

mod listen;
const MAIN_PORT: &str = "KL Essential 61 mk3 MIDI";
const INQUIRY: &[u8] = &[0xf0, 0x7e, 0x7f, 6, 1, 0xf7];

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().nth(1).as_deref() == Some("--listen") {
        return listen::capture(std::env::args().nth(2).ok_or("Expected seconds")?.parse()?);
    }
    let mut input = MidiInput::new("KeyLab identity input")?;
    let output = MidiOutput::new("KeyLab identity output")?;
    let Some(port_name) = std::env::args().nth(1) else {
        for port in input.ports() {
            println!("Input  {}", input.port_name(&port)?);
        }
        for port in output.ports() {
            println!("Output {}", output.port_name(&port)?);
        }
        return Ok(());
    };
    if port_name != MAIN_PORT {
        return Err("Expected the main KeyLab Essential 61 mk3 MIDI port".into());
    }
    let sources: Vec<_> = input
        .ports()
        .into_iter()
        .filter(|port| input.port_name(port).ok().as_ref() == Some(&port_name))
        .collect();
    let destinations: Vec<_> = output
        .ports()
        .into_iter()
        .filter(|port| output.port_name(port).ok().as_ref() == Some(&port_name))
        .collect();
    let ([source], [destination]) = (sources.as_slice(), destinations.as_slice()) else {
        return Err("Expected exactly one matching input and output".into());
    };
    let (sender, receiver) = mpsc::sync_channel(1);
    input.ignore(Ignore::None);
    let _listener = input.connect(
        source,
        "Identity reply",
        move |_, data, _| {
            if data.starts_with(&[0xf0, 0x7e])
                && data.get(3..8) == Some(&[6, 2, 0, 0x20, 0x6b])
                && data.last() == Some(&0xf7)
            {
                let _ = sender.try_send(data.to_vec());
            }
        },
        (),
    )?;
    let mut connection = output.connect(destination, "Identity inquiry")?;
    connection.send(INQUIRY)?;
    let response = receiver.recv_timeout(Duration::from_secs(3))?;
    println!(
        "{}",
        response
            .iter()
            .map(|byte| format!("{byte:02X}"))
            .collect::<Vec<_>>()
            .join(" ")
    );
    Ok(())
}

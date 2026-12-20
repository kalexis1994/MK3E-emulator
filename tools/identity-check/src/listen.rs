//! Passive capture of channel voice traffic on the main keyboard input.
//! Excludes SysEx, active sensing and clock. Never opens an output.
use midir::{Ignore, MidiInput};
use std::{
    error::Error,
    sync::mpsc,
    time::{Duration, Instant},
};

pub fn capture(seconds: u64) -> Result<(), Box<dyn Error>> {
    if !(1..=300).contains(&seconds) {
        return Err("Expected a capture of 1 to 300 seconds".into());
    }
    let mut input = MidiInput::new("KeyLab performance capture")?;
    let sources: Vec<_> = input
        .ports()
        .into_iter()
        .filter(|port| {
            input
                .port_name(port)
                .is_ok_and(|name| name == super::MAIN_PORT)
        })
        .collect();
    let [source] = sources.as_slice() else {
        return Err("Expected one keyboard input".into());
    };
    input.ignore(Ignore::All);
    let (sender, receiver) = mpsc::sync_channel(1024);
    let _connection = input.connect(
        source,
        "Observe KeyLab",
        move |timestamp, bytes, _| {
            if matches!(bytes.first(), Some(0x80..=0xef)) {
                let _ = sender.try_send((timestamp, bytes.to_vec()));
            }
        },
        (),
    )?;
    let end = Instant::now() + Duration::from_secs(seconds);
    eprintln!("Listening on {} for {seconds} seconds", super::MAIN_PORT);
    while Instant::now() < end {
        let Ok((timestamp, message)) =
            receiver.recv_timeout(end.saturating_duration_since(Instant::now()))
        else {
            break;
        };
        println!("{{\"microseconds\":{timestamp},\"bytes\":{message:?}}}");
    }
    Ok(())
}

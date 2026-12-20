//! Headless peer for RackForge's opt-in integration test. No stock image,
//! interface, audio device or physical controller is opened.
use anyhow::{Result, ensure};
use keylab61_lab::emulation::{CustomFirmware, PanelButton::*, VirtualCable};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

fn main() -> Result<()> {
    let out = PathBuf::from(std::env::args_os().nth(1).expect("Output directory"));
    fs::create_dir_all(&out)?;
    let mut guest = CustomFirmware::power_on()?;
    let logo = guest.display().clone();
    logo.save_preview(&out.join("waiting.png"))?;
    let mut cable = VirtualCable::bind(0)?;
    println!("{}", cable.port()?);
    std::io::stdout().flush()?;
    let start = Instant::now();
    let mut last = guest.frame_number();
    let mut index = 0;
    let mut reattached = false;
    let mut animation = None;
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "Timed out waiting for SMALL"
        );
        cable.poll(&mut guest)?;
        if guest.frame_number() != last {
            last = guest.frame_number();
            if !guest.linked() {
                ensure!(
                    guest.display() == &logo && index >= 20,
                    "Unexpected link loss after frame {index}"
                );
                println!(
                    "Received {index} LCD changes, {} animated changes in {:?}. Native waiting screen restored.",
                    index - 13,
                    animation.unwrap_or(start).elapsed()
                );
                reattached = true;
            } else if reattached {
                fs::write(out.join("resumed.raw"), guest.display().bytes())?;
                return Ok(());
            } else {
                if index <= 9 {
                    fs::write(
                        out.join(format!("frame-{index}.raw")),
                        guest.display().bytes(),
                    )?;
                }
                match index {
                    0 => guest.input([Soft4], 0)?,
                    1 => guest.input([], -7)?,
                    2 => guest.input([Encoder], 0)?,
                    3 => {
                        guest.display().save_preview(&out.join("eq.png"))?;
                        guest.input([Encoder], 0)?;
                    }
                    4 => guest.input([], 2)?,
                    5 => guest.input([Soft4], 0)?,
                    6..=8 => guest.input([Soft3], 0)?,
                    12 => {
                        guest.display().save_preview(&out.join("spectrum.png"))?;
                        animation = Some(Instant::now());
                    }
                    _ => {}
                }
                index += 1;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

//! Headless peer for RackForge's opt-in integration test. No stock image,
//! interface, audio device or physical controller is opened.
use anyhow::{Result, ensure};
use keylab61_lab::display::Framebuffer;
use keylab61_lab::emulation::{
    CableEndpoint, CustomFirmware, NativeTerminal, PanelButton, PanelButton::*, VirtualCable,
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

// Compare both ARM builds on every exchange, including animated frames.
struct Pair {
    guest: CustomFirmware,
    native: NativeTerminal,
    strokes: u32,
}
impl Pair {
    fn display(&self) -> &Framebuffer {
        self.native.display()
    }
    fn frame_number(&self) -> u64 {
        self.guest.frame_number()
    }
    fn linked(&self) -> bool {
        self.guest.linked()
    }
    fn input<const N: usize>(&mut self, buttons: [PanelButton; N], delta: i8) -> Result<()> {
        self.guest.input(buttons, delta)?;
        self.native.scan(&buttons, delta, 0)?;
        self.native.scan(&[], 0, 1)
    }
}
impl CableEndpoint for Pair {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        let expected = self.guest.exchange(packet)?;
        let play = packet[3] == 3;
        let key = (self.strokes % 61) as u8;
        if play {
            self.native.set_key(key, true, 1)?;
        }
        let actual = self.native.exchange(packet)?;
        if play {
            ensure!(
                self.native.midi_in()? == [[9, 144, 36 + key, 127]],
                "MIDI press lost during Present"
            );
            self.native.set_key(key, false, 0)?;
            ensure!(
                self.native.midi_in()? == [[8, 128, 36 + key, 0]],
                "MIDI release lost during Present"
            );
            self.strokes += 1;
        }
        ensure!(
            expected == actual
                && self.guest.display() == self.native.display()
                && self.guest.lights() == &self.native.lights()?,
            "ARM terminals diverged"
        );
        Ok(actual)
    }
    fn detach(&mut self) -> Result<()> {
        self.guest.detach()?;
        self.native.detach()?;
        ensure!(
            self.guest.display() == self.native.display()
                && self.guest.lights() == &self.native.lights()?,
            "Detach mismatch"
        );
        Ok(())
    }
}
fn main() -> Result<()> {
    let out = PathBuf::from(std::env::args_os().nth(1).expect("Output directory"));
    fs::create_dir_all(&out)?;
    let mut guest = Pair {
        guest: CustomFirmware::power_on()?,
        native: NativeTerminal::power_on()?,
        strokes: 0,
    };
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
                    "Both ARM images matched across {index} LCD changes, {} animated changes in {:?}. {} MIDI note pairs and soft key colors checked. Native waiting screen restored.",
                    index - 13,
                    animation.unwrap_or(start).elapsed(),
                    guest.strokes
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
                    // The gallery is bounded. Move from Studio to Parametric EQ.
                    1 => guest.input([], 23)?,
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

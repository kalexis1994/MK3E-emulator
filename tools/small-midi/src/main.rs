//! PC-side adapter for the dedicated SMALL display, never the vendor MIDI ports.
use anyhow::{Context, Result, bail, ensure};
use midir::{Ignore, MidiInput, MidiOutput};
use std::{sync::mpsc, time::Duration};

mod bridge;
#[path = "../../../firmware/native-firmware/src/control_protocol.rs"]
mod control_protocol;
mod demo;
mod display_transfer;
#[path = "../../../firmware/custom-firmware/src/font.rs"]
mod font;
mod frame_patch;
mod frame_route;
mod gallery;
mod mapping;
#[cfg(test)]
#[path = "../../../firmware/native-firmware/src/packed_frame.rs"]
mod packed_frame;
mod panel_check;
#[cfg(test)]
use wire as small_wire;
#[path = "../../../firmware/native-firmware/src/panel_protocol.rs"]
#[allow(dead_code)]
mod panel_protocol;
#[path = "../../../firmware/native-firmware/src/panel_settings.rs"]
mod panel_settings;
mod performance;
#[path = "../../../firmware/native-firmware/src/performance_protocol.rs"]
mod performance_protocol;
#[path = "../../../firmware/native-firmware/src/refresh_protocol.rs"]
#[allow(dead_code)]
mod refresh_protocol;
#[path = "../../../firmware/native-firmware/src/settling_protocol.rs"]
mod settling_protocol;
mod surface;
use panel_settings::PanelSettings;
#[path = "../../../firmware/custom-firmware/src/geometry.rs"]
mod geometry;
#[path = "../../../firmware/custom-firmware/src/lcd.rs"]
mod lcd;
#[path = "../../../firmware/native-firmware/src/small_wire.rs"]
#[allow(dead_code)]
mod wire;

const NAME: &str = "RackForge SMALL MIDI";
const HELLO: &[u8] = b"RF\x01\x01\0\0";
const CAPS: &[u8] = b"RF\x01\x02\x06\0\x80\x40\x01\0\0\x0f";
const PANEL_CAPS: &[u8] = b"RF\x01\x02\x06\0\x80\x40\x01\x04\x01\x0f";
const POLL: &[u8] = b"RF\x01\x04\0\0";

struct Device {
    _input: midir::MidiInputConnection<()>,
    output: midir::MidiOutputConnection,
    responses: mpsc::Receiver<Vec<u8>>,
    sequence: u32,
    panel: bool,
    surface: bool,
    performance: bool,
    adjustable_settling: bool,
    controls: bool,
    refresh: bool,
    stream: bool,
    dma: bool,
    base: frame_patch::CommittedFrame,
}
impl Device {
    fn open(mut input: MidiInput, output: MidiOutput) -> Result<Self> {
        let sources: Vec<_> = input
            .ports()
            .into_iter()
            .filter(|p| input.port_name(p).ok().as_deref() == Some(NAME))
            .collect();
        let sinks: Vec<_> = output
            .ports()
            .into_iter()
            .filter(|p| output.port_name(p).ok().as_deref() == Some(NAME))
            .collect();
        let ([source], [sink]) = (sources.as_slice(), sinks.as_slice()) else {
            bail!("Expected exactly one RackForge SMALL MIDI pair")
        };
        input.ignore(Ignore::None);
        let (send, responses) = mpsc::sync_channel(1);
        let listener = input
            .connect(
                source,
                "SMALL replies",
                move |_, bytes, _| {
                    let mut packet = [0; 42];
                    if let Some(n) = wire::decode(bytes, &mut packet) {
                        let _ = send.try_send(packet[..n].to_vec());
                    }
                },
                (),
            )
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let connection = output
            .connect(sink, "SMALL requests")
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(Self {
            _input: listener,
            output: connection,
            responses,
            sequence: 0,
            panel: false,
            surface: false,
            performance: false,
            adjustable_settling: false,
            controls: false,
            refresh: false,
            stream: false,
            dma: false,
            base: Default::default(),
        })
    }
    fn exchange_raw(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        let mut data = [0; wire::MAX_SYSEX];
        let n = wire::encode(packet, &mut data).context("Invalid SMALL packet")?;
        self.output
            .send(&data[..n])
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(self.responses.recv_timeout(Duration::from_millis(900))?)
    }
    fn request(&mut self, packet: &[u8]) -> Result<Vec<u8>> {
        let config = PanelSettings::parse(packet);
        ensure!(
            packet == HELLO
                || (self.panel && config.is_some())
                || packet == POLL
                || (packet.starts_with(b"RF\x01\x03")
                    && packet.len() >= 23
                    && packet.len() == 23 + 128 * packet[10].count_ones() as usize
                    && packet.len() == 6 + u16::from_le_bytes([packet[4], packet[5]]) as usize),
            "Invalid SMALL request"
        );
        let patch = if self.refresh && packet[3] == 3 {
            self.base.encode(packet)
        } else {
            None
        };
        let reply = self.exchange_raw(patch.as_deref().unwrap_or(packet))?;
        if packet == HELLO {
            self.base = Default::default();
            self.sequence = 0;
            self.dma = reply == refresh_protocol::DMA_CAPABILITIES;
            self.stream = self.dma || reply == refresh_protocol::STREAM_CAPABILITIES;
            self.refresh = self.stream || reply == refresh_protocol::CAPABILITIES;
            self.controls = self.refresh || reply == control_protocol::CAPABILITIES;
            self.adjustable_settling = self.controls || reply == settling_protocol::CAPABILITIES;
            self.performance =
                self.adjustable_settling || reply == performance_protocol::CAPABILITIES;
            self.surface = self.performance || reply == panel_protocol::CAPABILITIES;
            self.panel = self.surface || reply == PANEL_CAPS;
            ensure!(reply == CAPS || self.panel, "Expected SMALL capabilities");
            if self.surface {
                let mut caps = PANEL_CAPS.to_vec();
                caps[11] = reply[11];
                return Ok(caps);
            }
        } else if let Some(settings) = config {
            let mut expected = settings.packet();
            expected[3] = 7;
            ensure!(reply == expected, "Panel settings not confirmed");
        } else {
            ensure!(
                (10..=36).contains(&reply.len())
                    && reply[..4] == *b"RF\x01\x05"
                    && (self.panel || reply.len() == 10)
                    && reply[10..].iter().all(|code| (1..=11).contains(code)),
                "Panel rejected the update or sent invalid gestures"
            );
            let expected = if packet == POLL {
                self.sequence
            } else {
                u32::from_le_bytes(packet[6..10].try_into()?)
            };
            ensure!(reply[6..10] == expected.to_le_bytes(), "Wrong sequence");
            if self.refresh && packet != POLL {
                self.base.commit(packet);
            }
            self.sequence = expected;
        }
        Ok(reply)
    }
}
fn main() -> Result<()> {
    if std::env::args().nth(1).as_deref() == Some("preview") {
        std::fs::write("out/small-midi-check/preview.bin", demo::screen(12))?;
        return Ok(());
    }
    let input = MidiInput::new("SMALL input")?;
    let output = MidiOutput::new("SMALL output")?;
    let mode = std::env::args().nth(1);
    if std::env::var("RF_SMALL_GALLERY").as_deref() == Ok("1") {
        let directory = std::path::PathBuf::from(
            std::env::args_os()
                .nth(1)
                .context("Expected gallery test output")?,
        );
        return gallery::run(&mut Device::open(input, output)?, &directory);
    }
    match mode.as_deref() {
        None | Some("ports") => {
            for p in input.ports() {
                println!("IN {}", input.port_name(&p)?);
            }
            for p in output.ports() {
                println!("OUT {}", output.port_name(&p)?);
            }
        }
        Some("demo") => demo::run(&mut Device::open(input, output)?)?,
        Some("panel-check") => panel_check::run(&mut Device::open(input, output)?)?,
        Some(
            command @ ("refresh-check" | "refresh-full-check" | "refresh-play"
            | "refresh-full-play"),
        ) => performance::refresh_check::run(&mut Device::open(input, output)?, command)?,
        Some("frame-check") => performance::frame_check::run(&mut Device::open(input, output)?)?,
        Some("performance-check") => {
            let thresholds = performance::settings(std::env::args().skip(2))?;
            performance::check(&mut Device::open(input, output)?, thresholds)?
        }
        Some("surface-check") => surface::check(
            &mut Device::open(input, output)?,
            surface::Diagnostic::Surface,
        )?,
        Some("switch-check") => surface::check(
            &mut Device::open(input, output)?,
            surface::Diagnostic::Switches,
        )?,
        Some("bridge") => bridge::run(&mut Device::open(input, output)?)?,
        _ => bail!(
            "Expected ports, demo, panel-check, surface-check, switch-check, frame-check, refresh-check, refresh-full-check, refresh-play, refresh-full-play, performance-check or bridge"
        ),
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_midi_packing_boundaries() {
        for n in 6..=wire::MAX_PACKET {
            let mut packet: Vec<_> = (0..n).map(|i| (i * 79) as u8).collect();
            packet[..4].copy_from_slice(b"RF\x01\x03");
            packet[4..6].copy_from_slice(&((n - 6) as u16).to_le_bytes());
            let mut raw = [0; wire::MAX_SYSEX];
            let size = wire::encode(&packet, &mut raw).unwrap();
            let mut reply = [0; wire::MAX_PACKET];
            assert_eq!(wire::decode(&raw[..size], &mut reply), Some(n));
            assert_eq!(&reply[..n], packet);
            raw[size - 2] ^= 1;
            assert_eq!(wire::decode(&raw[..size], &mut reply), None);
        }
    }
}

#[cfg(test)]
mod packed_frame_tests;

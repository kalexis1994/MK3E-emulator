//! Small set of offline host messages for verifying the original MIDI parser.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum MidiCable {
    #[default]
    Midi = 0,
    DinThru = 1,
    McuHui = 2,
    Alv = 3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case", deny_unknown_fields)]
pub enum HostMessage {
    Identity,
    Start,
    Stop,
    Continue,
    TimingClock,
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8, velocity: u8 },
    ControlChange { channel: u8, control: u8, value: u8 },
    DawSession { enabled: bool },
    DawProgram,
    ArturiaProgram,
    UserProgram { slot: u8 },
    CurrentProgram,
    Light { id: u8, rgb: [u8; 3] },
    Header { text: String },
    Body { first: String, second: String },
    ClearDisplay,
}

impl HostMessage {
    pub(super) fn packets(&self, cable: MidiCable) -> Result<Vec<u8>> {
        let port = (cable as u8) << 4;
        let voice = |kind: u8, channel: u8, first: u8, second: u8| {
            ensure!(
                (1..=16).contains(&channel) && first < 128 && second < 128,
                "Expected MIDI channel 1..16 and seven-bit data"
            );
            Ok(vec![
                port | kind,
                (kind << 4) | (channel - 1),
                first,
                second,
            ])
        };
        let mut bytes = vec![0xf0, 0, 0x20, 0x6b, 0x7f, 0x42];
        match self {
            Self::NoteOn {
                channel,
                note,
                velocity,
            } => return voice(9, *channel, *note, *velocity),
            Self::NoteOff {
                channel,
                note,
                velocity,
            } => return voice(8, *channel, *note, *velocity),
            Self::ControlChange {
                channel,
                control,
                value,
            } => return voice(11, *channel, *control, *value),
            Self::Start => return Ok(vec![port | 15, 0xfa, 0, 0]),
            Self::Continue => return Ok(vec![port | 15, 0xfb, 0, 0]),
            Self::Stop => return Ok(vec![port | 15, 0xfc, 0, 0]),
            Self::TimingClock => return Ok(vec![port | 15, 0xf8, 0, 0]),
            Self::Identity => bytes = vec![0xf0, 0x7e, 0x7f, 6, 1],
            Self::DawSession { enabled } => bytes.extend([2, 15, 64, 90, u8::from(*enabled)]),
            Self::CurrentProgram => bytes.extend([1, 0x11, 0x40, 2]),
            Self::ArturiaProgram => bytes.extend([0x21, 0x11, 0x40, 2, 0, 0]),
            Self::UserProgram { slot } => bytes.extend([
                0x21,
                0x11,
                0x40,
                2,
                0,
                super::user_program::program_number(*slot)?,
            ]),
            Self::DawProgram => bytes.extend([0x21, 0x11, 0x40, 2, 0, 1]),
            Self::Light { id, rgb } => {
                ensure!(
                    *id < 36 && rgb.iter().all(|channel| *channel <= 127),
                    "Expected LED 0..35 and seven-bit RGB values"
                );
                bytes.extend([4, 1, 0x16, *id]);
                bytes.extend(rgb);
            }
            Self::Header { text } => {
                bytes.extend([4, 1, 0x60, 1, 2]);
                append_text(&mut bytes, text)?;
                bytes.push(0);
            }
            Self::Body { first, second } => {
                bytes.extend([4, 1, 0x60, 0x12, 1]);
                append_text(&mut bytes, first)?;
                bytes.push(2);
                append_text(&mut bytes, second)?;
                bytes.push(0);
            }
            Self::ClearDisplay => bytes.extend([4, 1, 0x60, 0x61]),
        }
        bytes.push(0xf7);
        let mut packets = Vec::new();
        for chunk in bytes.chunks(3) {
            let code = if chunk.last() == Some(&0xf7) {
                4 + chunk.len() as u8
            } else {
                4
            };
            let mut packet = [port | code, 0, 0, 0];
            packet[1..=chunk.len()].copy_from_slice(chunk);
            packets.extend(packet);
        }
        Ok(packets)
    }
}

fn append_text(output: &mut Vec<u8>, text: &str) -> Result<()> {
    ensure!(
        text.len() <= 18 && text.bytes().all(|byte| (32..=126).contains(&byte)),
        "Expected up to 18 printable ASCII characters"
    );
    output.extend(text.as_bytes());
    output.push(0);
    Ok(())
}

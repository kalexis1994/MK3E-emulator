//! Validate a complete reply before exposing any event to the caller.
use super::*;

fn timestamp(reply: &[u8], kind: u8) -> Result<u32> {
    ensure!(
        (10..=36).contains(&reply.len())
            && reply.starts_with(&[b'R', b'F', 1, kind, (reply.len() - 6) as u8, 0]),
        "Invalid performance reply"
    );
    Ok(u32::from_le_bytes(reply[6..10].try_into()?))
}
fn check_loss(count: &[u8]) -> Result<()> {
    let lost = u16::from_le_bytes(count.try_into()?);
    ensure!(
        lost == 0,
        "Lost {lost} performance events. Restart to resynchronize."
    );
    Ok(())
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct Contacts {
    pub first: u64,
    pub second: u64,
    pub down: u64,
}
impl Contacts {
    pub fn parse(reply: &[u8]) -> Result<(u32, Self)> {
        let tick = timestamp(reply, 17)?;
        ensure!(reply.len() == 36, "Incomplete contacts");
        check_loss(&reply[34..])?;
        let values = Self {
            first: u64::from_le_bytes(reply[10..18].try_into()?),
            second: u64::from_le_bytes(reply[18..26].try_into()?),
            down: u64::from_le_bytes(reply[26..34].try_into()?),
        };
        ensure!(
            (values.first | values.second | values.down) >> 61 == 0,
            "Invalid key index"
        );
        Ok((tick, values))
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct PadReadings {
    pub raw: [u16; 8],
    pub pressure: [u8; 8],
    pub down: u8,
    pub fault: u8,
}
impl PadReadings {
    pub fn parse(reply: &[u8]) -> Result<(u32, Self)> {
        let tick = timestamp(reply, 19)?;
        ensure!(reply.len() == 36 && reply[35] <= 2, "Invalid pad report");
        let raw =
            std::array::from_fn(|i| u16::from_le_bytes([reply[10 + i * 2], reply[11 + i * 2]]));
        let pressure: [u8; 8] = reply[26..34].try_into()?;
        let down = reply[34];
        ensure!(
            raw.iter().all(|v| *v <= 4095)
                && pressure
                    .iter()
                    .enumerate()
                    .all(|(i, v)| *v <= 127 && (*v == 0 || down & (1 << i) != 0)),
            "Invalid pad sample"
        );
        Ok((
            tick,
            Self {
                raw,
                pressure,
                down,
                fault: reply[35],
            },
        ))
    }
}

pub(super) struct Note {
    pub message: [u8; 3],
    pub age: u8,
    pub measurement: u16,
}
pub(super) struct NoteBatch {
    pub tick: u32,
    pub events: Vec<Note>,
    pub lost: u16,
}
impl NoteBatch {
    pub fn parse(reply: &[u8]) -> Result<Self> {
        let batch = Self::drain(reply)?;
        anyhow::ensure!(
            batch.lost == 0,
            "Lost {} performance events. Restart to resynchronize.",
            batch.lost
        );
        Ok(batch)
    }

    /// LCD sessions consume no notes. A gap still matters for diagnostics,
    /// but cannot invalidate an independent panel or position snapshot.
    pub fn drain(reply: &[u8]) -> Result<Self> {
        let tick = timestamp(reply, 21)?;
        ensure!(
            reply.len() >= 12 && reply.len().is_multiple_of(6),
            "Invalid note batch"
        );
        let lost = u16::from_le_bytes(reply[10..12].try_into()?);
        let mut events = Vec::new();
        for entry in reply[12..].chunks_exact(6) {
            let message: [u8; 3] = entry[..3].try_into()?;
            let [status, note, value] = message;
            let measurement = u16::from_le_bytes(entry[4..].try_into()?);
            let source = match status {
                0x90 | 0x80 => (36..=96).contains(&note),
                0x99 | 0x89 => PAD_NOTES.contains(&note) && measurement <= 4095,
                _ => false,
            };
            let valid_edge = if status & 0xf0 == 0x90 {
                (1..=127).contains(&value)
            } else {
                value == 0 && measurement == 0
            };
            ensure!(source && valid_edge, "Invalid note event");
            events.push(Note {
                message,
                age: entry[3],
                measurement,
            });
        }
        Ok(Self { tick, events, lost })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_only_complete_lossless_batches() {
        let mut reply = *b"RF\x01\x15\x0c\0\x12\0\0\0\0\0\x90\x60\x7f\x03\x01\0";
        let batch = NoteBatch::parse(&reply).unwrap();
        assert_eq!(
            (batch.tick, batch.events[0].age, batch.events[0].measurement),
            (18, 3, 1)
        );
        for size in 0..reply.len() {
            assert!(NoteBatch::parse(&reply[..size]).is_err());
        }
        for loss in [4, 5, 7] {
            reply[10] = loss;
            assert_eq!(NoteBatch::drain(&reply).unwrap().lost, u16::from(loss));
            assert!(NoteBatch::parse(&reply).is_err());
        }
        reply[10] = 0;
        reply[13] = 97;
        assert!(NoteBatch::drain(&reply).is_err());
        assert!(NoteBatch::parse(&reply).is_err());
        reply[12] = 0x99;
        reply[13] = 36;
        assert!(NoteBatch::parse(&reply).is_ok());
        reply[17] = 16;
        assert!(NoteBatch::parse(&reply).is_err());
    }
    #[test]
    fn rejects_phantom_contacts_and_invalid_pressure() {
        let mut frame = [0; 36];
        frame[..6].copy_from_slice(b"RF\x01\x11\x1e\0");
        frame[17] = 16;
        assert_eq!(Contacts::parse(&frame).unwrap().1.first, 1 << 60);
        frame[17] = 32;
        assert!(Contacts::parse(&frame).is_err());
        frame[3] = 19;
        assert!(PadReadings::parse(&frame).is_err());
        frame[17] = 15;
        frame[26] = 127;
        assert!(PadReadings::parse(&frame).is_err());
        frame[34] = 1;
        assert!(PadReadings::parse(&frame).is_ok());
    }
    #[test]
    fn validates_hysteresis_before_opening_device() {
        for (a, r, valid) in [
            (0, 0, false),
            (20, 20, false),
            (1, 0, true),
            (4095, 4094, true),
            (4096, 0, false),
        ] {
            assert_eq!(
                settings([a.to_string(), r.to_string()].into_iter()).is_ok(),
                valid
            );
        }
    }
}

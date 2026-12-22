//! Keep physical readings and quadrature counts independent of MIDI mappings.
use super::*;
use crate::control_protocol::{ANALOG, ROTARY};

const LABELS: [&str; 12] = [
    "Fader 1",
    "Fader 2",
    "Fader 3",
    "Fader 4",
    "Fader 5",
    "Fader 6",
    "Fader 7",
    "Fader 8",
    "Fader 9",
    "Pitch",
    "Modulation",
    "Pedal",
];
// Suppress small ADC changes only in the console. Extrema include every sample.
const LOG_STEP: u16 = 24;

fn page(bytes: &[u8], kind: u8) -> Result<Option<u32>> {
    ensure!(
        bytes.len() == 36 && bytes[..6] == [b'R', b'F', 1, kind, 30, 0] && bytes[35] <= 1,
        "Invalid control page {kind}"
    );
    Ok((bytes[35] == 1).then_some(u32::from_le_bytes(bytes[6..10].try_into()?)))
}

fn words<const N: usize>(bytes: &[u8]) -> [u16; N] {
    std::array::from_fn(|i| u16::from_le_bytes([bytes[10 + i * 2], bytes[11 + i * 2]]))
}

pub(super) fn analog_sample(bytes: &[u8]) -> Result<Option<(u32, [u16; 12])>> {
    let Some(tick) = page(bytes, 25)? else {
        return Ok(None);
    };
    ensure!(bytes[34] == 0, "Control ADC fault {}", bytes[34]);
    let raw = words::<12>(bytes);
    ensure!(
        raw.iter().all(|&x| x <= 4095),
        "Invalid 12-bit control reading"
    );
    Ok(Some((tick, raw)))
}

pub(super) struct RotarySample {
    pub tick: u32,
    pub invalid: u16,
    pub phases: u32,
    pub counters: [i16; 9],
}

pub(super) fn rotary_sample(bytes: &[u8]) -> Result<Option<RotarySample>> {
    let Some(tick) = page(bytes, 27)? else {
        return Ok(None);
    };
    let invalid = u16::from_le_bytes(bytes[28..30].try_into()?);
    let phases = u32::from_le_bytes(bytes[30..34].try_into()?);
    ensure!(
        invalid < 512 && phases < 1 << 18 && bytes[34] == 0,
        "Invalid encoder report"
    );
    Ok(Some(RotarySample {
        tick,
        invalid,
        phases,
        counters: words::<9>(bytes).map(|v| v as i16),
    }))
}

#[derive(Default)]
pub(super) struct Monitor {
    pedal: pedal::Pedal,
    baseline: Option<[u16; 12]>,
    minimum: [u16; 12],
    maximum: [u16; 12],
    last_logged: [u16; 12],
    previous: [i16; 9],
    positive: [u64; 9],
    negative: [u64; 9],
    invalid: u16,
}

impl Monitor {
    pub(super) fn poll(&mut self, device: &mut Device) -> Result<()> {
        self.pedal.refresh()?;
        self.analog(&device.exchange_raw(ANALOG)?)?;
        self.rotary(&device.exchange_raw(ROTARY)?)
    }

    fn analog(&mut self, bytes: &[u8]) -> Result<()> {
        let Some((tick, raw)) = analog_sample(bytes)? else {
            return Ok(());
        };
        self.pedal.observe(tick, raw[11]);
        let initial = self.baseline.is_none();
        if initial {
            self.baseline = Some(raw);
            self.minimum = raw;
            self.maximum = raw;
        }
        for (i, value) in raw.into_iter().enumerate() {
            self.minimum[i] = self.minimum[i].min(value);
            self.maximum[i] = self.maximum[i].max(value);
            if initial || value.abs_diff(self.last_logged[i]) >= LOG_STEP {
                println!("{tick} ms {} raw={value}", LABELS[i]);
                self.last_logged[i] = value;
            }
        }
        Ok(())
    }

    fn rotary(&mut self, bytes: &[u8]) -> Result<()> {
        let Some(RotarySample {
            tick,
            invalid,
            phases,
            counters,
        }) = rotary_sample(bytes)?
        else {
            return Ok(());
        };
        if invalid != self.invalid {
            println!("{tick} ms encoder diagonal transitions mask={invalid:03x}");
            self.invalid = invalid;
        }
        for (i, current) in counters.into_iter().enumerate() {
            // One poll interval is much shorter than a half counter wrap at 1 kHz.
            let change = current.wrapping_sub(self.previous[i]);
            self.previous[i] = current;
            if change == 0 {
                continue;
            }
            if change > 0 {
                self.positive[i] += change as u64;
            } else {
                self.negative[i] += u64::from(change.unsigned_abs());
            }
            println!(
                "{tick} ms Knob {} transitions={change:+} phase={}",
                i + 1,
                (phases >> (2 * i)) & 3
            );
        }
        Ok(())
    }

    pub(super) fn report(&self) {
        if let Some(start) = self.baseline {
            for (i, name) in LABELS.iter().enumerate() {
                println!(
                    "{name} initial={} min={} max={}",
                    start[i], self.minimum[i], self.maximum[i]
                );
            }
        }
        println!(
            "Knob net transitions by direction positive={:?} negative={:?} diagonal_mask={:03x}",
            self.positive, self.negative, self.invalid
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(kind: u8) -> [u8; 36] {
        let mut data = [0; 36];
        data[..6].copy_from_slice(&[82, 70, 1, kind, 30, 0]);
        data[35] = 1;
        data
    }

    #[test]
    fn pedal_preserves_endpoints_and_partial_travel_without_assuming_polarity() {
        let mut state = Monitor::default();
        let mut data = example(25);
        data[35] = 0;
        state.analog(&data).unwrap();
        assert!(state.baseline.is_none());
        data[35] = 1;
        for value in [4095u16, 0, 1930, 1940] {
            data[32..34].copy_from_slice(&value.to_le_bytes());
            state.analog(&data).unwrap();
        }
        assert_eq!(
            (state.minimum[11], state.maximum[11], state.last_logged[11]),
            (0, 4095, 1930)
        );
        data[33] = 16;
        assert!(state.analog(&data).is_err());
        data[33] = 0;
        data[34] = 2;
        assert!(state.analog(&data).is_err());
    }

    #[test]
    fn knobs_count_wrap_in_both_directions_and_validate_flags() {
        let mut state = Monitor::default();
        let mut data = example(27);
        state.previous[8] = i16::MAX;
        for value in [i16::MIN, i16::MAX] {
            data[26..28].copy_from_slice(&value.to_le_bytes());
            state.rotary(&data).unwrap();
        }
        assert_eq!((state.positive[8], state.negative[8]), (1, 1));
        for i in 0..36 {
            assert!(state.rotary(&data[..i]).is_err());
        }
        for i in [29, 33, 34, 35] {
            let mut invalid = data;
            invalid[i] = 255;
            assert!(state.rotary(&invalid).is_err());
        }
    }
}

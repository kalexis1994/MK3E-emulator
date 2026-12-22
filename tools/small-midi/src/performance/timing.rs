//! Volatile tuning over the existing performance session.
use super::*;
use crate::settling_protocol::*;
use anyhow::Context;
use std::{fs, io::ErrorKind, path::PathBuf};

fn parse(text: &str) -> Result<u8> {
    let mut entries = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty());
    let (name, value) = entries
        .next()
        .and_then(|line| line.split_once('='))
        .context("Expected settle_us = 12")?;
    ensure!(
        name.trim() == "settle_us" && entries.next().is_none(),
        "Expected only settle_us"
    );
    let delay = value.trim().parse::<u8>()?;
    ensure!(
        write_timing(delay).is_some(),
        "Expected 1 to {MAX_US} microseconds"
    );
    Ok(delay)
}

#[derive(Debug, PartialEq, Eq)]
struct Timing {
    active: u8,
    requested: u8,
    peak_cycles: u16,
    scans: u32,
    first_only: u64,
    second_only: u64,
}

impl Timing {
    fn decode(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() == 32 && bytes.starts_with(b"RF\x01\x17\x1a\0"),
            "Unexpected timing response"
        );
        let report = Self {
            active: bytes[6],
            requested: bytes[7],
            peak_cycles: u16::from_le_bytes(bytes[10..12].try_into()?),
            scans: u32::from_le_bytes(bytes[12..16].try_into()?),
            first_only: u64::from_le_bytes(bytes[16..24].try_into()?),
            second_only: u64::from_le_bytes(bytes[24..32].try_into()?),
        };
        ensure!(
            write_timing(report.active).is_some()
                && write_timing(report.requested).is_some()
                && report.peak_cycles < 16000
                && (report.first_only | report.second_only) >> 61 == 0,
            "Invalid row timing data"
        );
        let timeouts = u16::from_le_bytes(bytes[8..10].try_into()?);
        ensure!(timeouts == 0, "Row timer stalled {timeouts} times");
        Ok(report)
    }

    fn log(&self) {
        let duration = f64::from(self.peak_cycles) / f64::from(CYCLES_PER_US);
        println!(
            "Row timing active_us={} requested_us={} scans={} peak_sweep_us={duration:.2} first_only={:016x} second_only={:016x}",
            self.active, self.requested, self.scans, self.first_only, self.second_only
        );
        if self.active != self.requested {
            println!("Release all keys to apply the pending delay.");
        }
    }
}

pub(super) fn set_delay(device: &mut Device, delay: u8) -> Result<bool> {
    let request = write_timing(delay).context("Invalid delay")?;
    let mut timing = Timing::decode(&device.exchange_raw(&request)?)?;
    // The firmware applies the setting only when the capture queue is
    // empty and all keys are released. Allow a quiet interval to catch up.
    for wait_ms in [100, 300] {
        ensure!(timing.requested == delay, "Unconfirmed row timing");
        if timing.active == delay {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(wait_ms));
        timing = Timing::decode(&device.exchange_raw(READ_TIMING)?)?;
    }
    ensure!(timing.requested == delay, "Unconfirmed row timing");
    Ok(timing.active == delay)
}

pub(super) fn scan_count(device: &mut Device) -> Result<u32> {
    let timing = Timing::decode(&device.exchange_raw(READ_TIMING)?)?;
    ensure!(
        timing.active == DEFAULT_US && timing.requested == DEFAULT_US,
        "Unexpected settling time"
    );
    Ok(timing.scans)
}

pub(super) struct LiveTiming {
    path: PathBuf,
    last_poll: Instant,
    last: Timing,
    last_error: Option<String>,
}
impl LiveTiming {
    pub fn connect(device: &mut Device) -> Result<Option<Self>> {
        if !device.adjustable_settling {
            return Ok(None);
        }
        let path = std::env::current_exe()?.with_file_name("keybed.txt");
        let last = Timing::decode(&device.exchange_raw(READ_TIMING)?)?;
        ensure!(
            last.active == DEFAULT_US && last.requested == DEFAULT_US,
            "Unexpected initial timing"
        );
        last.log();
        let mut controller = Self {
            path,
            last_poll: Instant::now(),
            last,
            last_error: None,
        };
        controller.refresh(device)?;
        Ok(Some(controller))
    }
    fn desired(&self) -> Result<u8> {
        match fs::read_to_string(&self.path) {
            Ok(text) => parse(&text),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(self.last.requested),
            Err(error) => Err(error.into()),
        }
    }
    fn refresh(&mut self, device: &mut Device) -> Result<()> {
        let desired = match self.desired() {
            Ok(value) => {
                self.last_error = None;
                value
            }
            Err(error) => {
                let message = error.to_string();
                if self.last_error.as_ref() != Some(&message) {
                    eprintln!("Ignoring keybed.txt: {message}");
                    self.last_error = Some(message);
                }
                self.last.requested
            }
        };
        let reply = if desired != self.last.requested {
            device.exchange_raw(&write_timing(desired).context("Invalid delay")?)?
        } else {
            device.exchange_raw(READ_TIMING)?
        };
        let next = Timing::decode(&reply)?;
        ensure!(
            next.requested == desired,
            "Device did not acknowledge row timing"
        );
        if next.active != self.last.active
            || next.requested != self.last.requested
            || next.first_only != self.last.first_only
            || next.second_only != self.last.second_only
        {
            next.log();
        }
        self.last = next;
        Ok(())
    }
    pub fn poll(&mut self, device: &mut Device) -> Result<()> {
        if self.last_poll.elapsed() >= Duration::from_millis(250) {
            self.refresh(device)?;
            self.last_poll = Instant::now();
        }
        Ok(())
    }
    pub fn report(&self, device: &mut Device) -> Result<()> {
        Timing::decode(&device.exchange_raw(READ_TIMING)?)?.log();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_accepts_one_bounded_delay() {
        assert_eq!(parse(include_str!("../../keybed.txt")).unwrap(), DEFAULT_US);
        for value in 1..=MAX_US {
            assert_eq!(
                parse(&format!("\u{feff}# wait\r\nsettle_us={value} # us")).unwrap(),
                value
            );
        }
        for bad in [
            "",
            "wait=10",
            "settle_us = -1",
            "settle_us=0",
            "settle_us=21",
            "settle_us=1\nsettle_us=2",
        ] {
            assert!(parse(bad).is_err());
        }
    }
    #[test]
    fn pending_and_fault_reports_are_distinct() {
        let mut reply = [0u8; 32];
        reply[..8].copy_from_slice(b"RF\x01\x17\x1a\0\x0c\x06");
        let report = Timing::decode(&reply).unwrap();
        assert_eq!((report.active, report.requested), (12, 6));
        for size in 0..32 {
            assert!(Timing::decode(&reply[..size]).is_err());
        }
        for (index, value) in [(6, 0), (7, 255), (8, 1), (23, 32), (31, 64), (11, 255)] {
            let mut invalid = reply;
            invalid[index] = value;
            assert!(Timing::decode(&invalid).is_err());
        }
    }
}

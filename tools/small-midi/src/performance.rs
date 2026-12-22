//! Explicit performance diagnostics. Never route notes to other MIDI clients.
use super::{Device, HELLO, performance_protocol::*};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};
mod controls;
pub(super) mod frame_check;
mod live;
pub(super) use live::LiveControls;
mod pedal;
pub(super) mod refresh_check;
mod reports;
mod timing;
use reports::{Contacts, NoteBatch, PadReadings};

pub(super) fn settings(mut arguments: impl Iterator<Item = String>) -> Result<Thresholds> {
    let limits = match (arguments.next(), arguments.next(), arguments.next()) {
        (None, None, None) => Thresholds {
            attack: 160,
            release: 64,
        },
        (Some(a), Some(r), None) => Thresholds {
            attack: a.parse()?,
            release: r.parse()?,
        },
        _ => anyhow::bail!("Usage: performance-check [attack release]"),
    };
    ensure!(
        Thresholds::parse(&limits.packet()).is_some(),
        "Expected 0 <= release < attack <= 4095"
    );
    Ok(limits)
}

pub(super) fn check(device: &mut Device, limits: Thresholds) -> Result<()> {
    device.request(HELLO)?;
    ensure!(
        device.performance,
        "Requires performance firmware 0.0.12 through 0.0.15"
    );
    let result = monitor(device, limits);
    let release = device.request(HELLO);
    result?;
    release?;
    println!("Performance scanner released.");
    Ok(())
}

fn arm(device: &mut Device, limits: Thresholds) -> Result<u8> {
    let mut command = limits.packet();
    let reply = device.exchange_raw(&command)?;
    command[3] = 15;
    command[4] = 5;
    ensure!(
        reply.len() == 11 && reply.starts_with(&command) && reply[10] <= 1,
        "Invalid performance handshake"
    );
    Ok(reply[10])
}

fn monitor(device: &mut Device, limits: Thresholds) -> Result<()> {
    let fault = arm(device, limits)?;
    println!(
        "Performance scanner active for 300 seconds. Attack {} release {}. ADC fault {}",
        limits.attack, limits.release, fault
    );
    let stop = std::env::var_os("RF_PANEL_STOP_FILE").map(std::path::PathBuf::from);
    let mut timing = timing::LiveTiming::connect(device)?;
    let start = Instant::now();
    let mut last_snapshot = None;
    let mut last_contacts = None;
    let mut last_pads = None;
    let mut range = ([4095u16; 8], [0u16; 8]);
    let mut controls = controls::Monitor::default();
    let mut keys = 0u64;
    let mut pads = 0u8;
    while start.elapsed().as_secs() < 300 && !stop.as_ref().is_some_and(|p| p.exists()) {
        if let Some(settings) = &mut timing {
            settings.poll(device)?;
        }
        let batch = NoteBatch::parse(&device.exchange_raw(EVENTS)?)?;
        for event in batch.events.iter() {
            let [status, note, velocity] = event.message;
            let (source, measurement) = if status & 15 == 9 {
                let pad = PAD_NOTES
                    .iter()
                    .position(|&n| n == note)
                    .expect("Validated pad");
                if velocity != 0 {
                    pads |= 1 << pad;
                }
                (format!("Pad {}", pad + 1), "peak")
            } else {
                if velocity != 0 {
                    keys |= 1u64 << (note - 36);
                }
                (format!("Key {}", note - 35), "travel_ms")
            };
            let edge = if status & 0xf0 == 0x90 { "on" } else { "off" };
            println!(
                "{} ms {source} {edge} note={note} velocity={velocity} {measurement}={} age_ms={}",
                batch.tick, event.measurement, event.age
            );
        }
        if last_snapshot.is_none_or(|t: Instant| t.elapsed() >= Duration::from_millis(20)) {
            let (tick, contacts) = Contacts::parse(&device.exchange_raw(CONTACTS)?)?;
            if last_contacts.replace(contacts) != Some(contacts) {
                println!(
                    "{tick} ms first={:016x} second={:016x} down={:016x}",
                    contacts.first, contacts.second, contacts.down
                );
            }
            let (tick, readings) = PadReadings::parse(&device.exchange_raw(PADS)?)?;
            if readings.fault == 0 {
                for (index, value) in readings.raw.iter().copied().enumerate() {
                    range.0[index] = range.0[index].min(value);
                    range.1[index] = range.1[index].max(value);
                }
            }
            if last_pads.replace(readings) != Some(readings) {
                println!(
                    "{tick} ms pads={:?} pressure={:?} down={:02x} adc_fault={}",
                    readings.raw, readings.pressure, readings.down, readings.fault
                );
            }
            if device.controls {
                controls.poll(device)?;
            }
            last_snapshot = Some(Instant::now());
        }
        if batch.events.len() < 4 {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    if device.controls {
        controls.poll(device)?;
        controls.report();
    }
    if let Some(settings) = &mut timing {
        settings.report(device)?;
    }
    println!(
        "Distinct attacks: {}/61 keys, {}/8 pads",
        keys.count_ones(),
        pads.count_ones()
    );
    if range.0[0] <= range.1[0] {
        println!("Sampled pad range: {:?} to {:?}", range.0, range.1);
    }
    Ok(())
}

//! Exercise inputs only through the simulated physical pins and timer ticks.
use super::*;
use crate::emulation::Rgb;

const KEYS: [[u32; 2]; 5] = [[512, 0], [1024, 0], [32768, 0], [0, 256], [0, 512]];
const OFF: [u32; 2] = [0; 2];
const REJECT: &[u8] = b"RF\x01\xff\0\0";

fn sample(cpu: &mut Cpu<'_>, levels: [u32; 2], ticks: usize) -> Result<()> {
    cpu.get_data_mut().buttons_low = levels;
    for _ in 0..ticks {
        interrupt::tick(cpu)?;
    }
    Ok(())
}

fn events(cpu: &mut Cpu<'_>, expected: &[u8]) -> Result<()> {
    let response = exchange(cpu, POLL, false)?;
    assert_eq!(response[3], 5);
    assert_eq!(&response[10..], expected);
    Ok(())
}

fn turn(cpu: &mut Cpu<'_>, phases: &[u32]) -> Result<()> {
    for &phase in phases {
        cpu.get_data_mut().phase = phase;
        interrupt::tick(cpu)?;
    }
    Ok(())
}

fn assert_lamps(cpu: &Cpu<'_>, soft: [Rgb; 4]) {
    let mut expected = [Rgb(0, 0, 0); 36];
    expected[24..28].copy_from_slice(&soft);
    assert_eq!(cpu.get_data().led_colors, Some(expected));
}

pub(super) fn verify_controls(cpu: &mut Cpu<'_>, waiting: &Framebuffer) -> Result<()> {
    let off = [Rgb(0, 0, 0); 4];
    let bright = [Rgb(63, 0, 0), Rgb(0, 63, 0), Rgb(0, 0, 63), Rgb(32, 63, 8)];
    assert_lamps(cpu, off);
    let mut first = vec![0; 1047];
    first[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
    first[11..23].copy_from_slice(&[63, 0, 0, 0, 63, 0, 0, 0, 63, 32, 63, 8]);
    sample(cpu, KEYS[0], 4)?;
    exchange(cpu, HELLO, false)?;
    exchange(cpu, &first, false)?;
    assert_lamps(cpu, bright);
    sample(cpu, OFF, 3)?;
    sample(cpu, KEYS[2], 2)?;
    sample(cpu, OFF, 3)?;
    events(cpu, &[])?;
    for key in KEYS {
        sample(cpu, key, 4)?;
        sample(cpu, OFF, 3)?;
    }
    turn(cpu, &[2, 0, 2, 3])?;
    events(cpu, &[1, 2, 3, 4, 9, 11, 10])?;
    for key in &KEYS[..4] {
        sample(cpu, *key, 654)?;
        sample(cpu, OFF, 3)?;
        events(
            cpu,
            &[5 + KEYS.iter().position(|k| k == key).unwrap() as u8],
        )?;
    }
    let config = b"RF\x01\x06\x05\0\xc8\0\x04\x01\x15";
    assert_eq!(
        exchange(cpu, config, false)?,
        b"RF\x01\x07\x05\0\xc8\0\x04\x01\x15"
    );
    assert_lamps(
        cpu,
        [Rgb(21, 0, 0), Rgb(0, 21, 0), Rgb(0, 0, 21), Rgb(11, 21, 3)],
    );
    sample(cpu, KEYS[0], 203)?;
    sample(cpu, OFF, 3)?;
    turn(cpu, &[2, 0])?;
    events(cpu, &[5])?;
    turn(cpu, &[1, 3])?;
    events(cpu, &[10])?;
    // A single reply fits 26 gestures. The remaining ordered events survive.
    for _ in 0..29 {
        turn(cpu, &[2, 0, 1, 3])?;
    }
    events(cpu, &[10; 26])?;
    events(cpu, &[10; 3])?;
    let mut lights_only = first[..23].to_vec();
    lights_only[4..11].copy_from_slice(&[17, 0, 2, 0, 0, 0, 0]);
    lights_only[11..].fill(0);
    cpu.get_data_mut().bus.transfers.clear();
    exchange(cpu, &lights_only, false)?;
    assert_lamps(cpu, off);
    assert!(cpu.get_data().bus.transfers.is_empty());
    let mut invalid = *config;
    invalid[8] = 3;
    assert_eq!(exchange(cpu, &invalid, false)?, REJECT);
    assert_eq!(decode_frame(&cpu.get_data().bus.transfers)?, *waiting);
    assert_eq!(exchange(cpu, config, false)?, REJECT);
    exchange(cpu, HELLO, false)?;
    exchange(cpu, &first, false)?;
    assert_lamps(cpu, bright);
    turn(cpu, &[2, 0])?;
    events(cpu, &[11])?;
    usb::reset(cpu)?;
    assert_lamps(cpu, off);
    assert_eq!(cpu.get_data().scans, 0);
    enumerate(cpu)?;
    exchange(cpu, HELLO, false)?;
    exchange(cpu, &first, false)?;
    assert_lamps(cpu, bright);
    cpu.get_data_mut().bus.transfers.clear();
    sample(cpu, OFF, 1999)?;
    assert_lamps(cpu, bright);
    sample(cpu, OFF, 1)?;
    assert_lamps(cpu, off);
    assert_eq!(decode_frame(&cpu.get_data().bus.transfers)?, *waiting);
    assert_eq!(exchange(cpu, POLL, false)?, REJECT);

    // An overflowing dial queue must never replay a truncated set of turns.
    exchange(cpu, HELLO, false)?;
    exchange(cpu, &first, false)?;
    for _ in 0..17 {
        turn(cpu, &[2, 0, 1, 3])?;
    }
    assert_eq!(exchange(cpu, POLL, false)?, REJECT);
    assert_lamps(cpu, off);
    exchange(cpu, HELLO, false)?;
    exchange(cpu, &first, false)?;
    events(cpu, &[])?;
    usb::reset(cpu)?;
    enumerate(cpu)?;
    Ok(())
}

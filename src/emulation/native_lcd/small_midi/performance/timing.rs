//! Give the ARM guest a controllable SysTick clock and synthetic residual input.
use super::*;
#[path = "../../../../../native-firmware/src/settling_protocol.rs"]
pub(super) mod protocol;
use protocol::{DEFAULT_US, MAX_US, READ_TIMING, write_timing};

pub(super) fn selected() -> bool {
    matches!(
        option_env!("RF_SMALL_MIDI"),
        Some("velocity" | "controls" | "refresh" | "stream" | "dma")
    )
}

#[derive(Default)]
pub(in crate::emulation::native_lcd) struct RowClock {
    counter: u32,
    elapsed: Option<u32>,
    required_cycles: u32,
    stalled: bool,
}

impl RowClock {
    pub(in crate::emulation::native_lcd) fn selected(&mut self) {
        self.elapsed = None;
    }
    pub(in crate::emulation::native_lcd) fn residual(&self) -> bool {
        self.elapsed.unwrap_or(0) < self.required_cycles
    }
    fn read(&mut self) -> u32 {
        // One simulated microsecond per counter read. This is not a cycle model.
        if !self.stalled {
            self.counter = (self.counter + 16000 - 16) % 16000;
            self.elapsed = Some(self.elapsed.map_or(0, |n| n + 16));
        }
        self.counter
    }
}

pub(super) fn install(cpu: &mut Cpu<'_>) -> Result<()> {
    cpu.get_data_mut().row_clock.required_cycles = 6 * protocol::CYCLES_PER_US;
    cpu.add_mem_hook(
        HookType::MEM_READ,
        0xe000_e018,
        0xe000_e01b,
        |cpu, _, addr, width, _| {
            assert_eq!(width, 4);
            let value = cpu.get_data_mut().row_clock.read();
            cpu.mem_write(addr, &value.to_le_bytes()).unwrap();
            true
        },
    )?;
    Ok(())
}

fn read_status(cpu: &mut Cpu<'_>) -> Result<Vec<u8>> {
    let data = exchange(cpu, READ_TIMING, false)?;
    assert_eq!(data.len(), 32);
    assert_eq!(&data[..6], b"RF\x01\x17\x1a\0");
    Ok(data)
}

pub(super) fn verify(cpu: &mut Cpu<'_>) -> Result<()> {
    let reject = b"RF\x01\xff\0\0";
    exchange(cpu, HELLO, false)?;
    assert_eq!(exchange(cpu, READ_TIMING, false)?, reject);
    for value in [0, MAX_US + 1, 255] {
        start(cpu)?;
        assert_eq!(exchange(cpu, &[82, 70, 1, 22, 1, 0, value], false)?, reject);
    }
    start(cpu)?;
    assert_eq!(&read_status(cpu)?[6..10], &[DEFAULT_US, DEFAULT_US, 0, 0]);
    verify_velocity_range(cpu)?;
    // Reproduce the old artifact with a finite short delay, then change it under load.
    exchange(cpu, &write_timing(1).unwrap(), false)?;
    ticks(cpu, 1)?;
    music::contacts(cpu, 24, true, false)?;
    ticks(cpu, 1)?;
    assert_eq!(drain(cpu)?, [[0x90, 60, 127, 0, 0, 0]]);
    music::contacts(cpu, 24, true, true)?;
    ticks(cpu, 1)?;
    let held = exchange(cpu, CONTACTS, false)?;
    assert_eq!(&held[10..18], &((1u64 << 56) | (1 << 24)).to_le_bytes());
    let reply = exchange(cpu, &write_timing(MAX_US).unwrap(), false)?;
    assert_eq!(&reply[6..8], &[1, MAX_US]);
    ticks(cpu, 2)?;
    assert_eq!(&read_status(cpu)?[6..8], &[1, MAX_US]);
    music::contacts(cpu, 24, false, false)?;
    ticks(cpu, 1)?;
    assert_eq!(read_status(cpu)?[6], 1);
    ticks(cpu, 1)?;
    let applied = read_status(cpu)?;
    assert_eq!(&applied[6..8], &[MAX_US, MAX_US]);
    assert_eq!(&applied[8..], &[0; 24]);
    assert_eq!(drain(cpu)?, [[0x80, 60, 0, 0, 0, 0]]);
    // Force the downcounter to wrap in the first row.
    cpu.get_data_mut().row_clock.counter = 48;
    music::contacts(cpu, 24, true, false)?;
    ticks(cpu, 10)?;
    music::contacts(cpu, 24, true, true)?;
    ticks(cpu, 1)?;
    assert_eq!(drain(cpu)?, [[0x90, 60, 88, 0, 10, 0]]);
    let report = read_status(cpu)?;
    assert_eq!(&report[16..24], &(1u64 << 24).to_le_bytes());
    assert_eq!(&report[24..32], &[0; 8]);
    assert_eq!(&report[12..16], &11u32.to_le_bytes());
    assert!(u16::from_le_bytes(report[10..12].try_into()?) >= u16::from(MAX_US) * 16 * 16);
    music::contacts(cpu, 24, false, false)?;
    ticks(cpu, 2)?;
    assert_eq!(drain(cpu)?.len(), 1);
    verify_chord(cpu)?;
    verify_backlog(cpu)?;
    start(cpu)?;
    assert_eq!(read_status(cpu)?[6], DEFAULT_US);
    Ok(())
}

fn verify_velocity_range(cpu: &mut Cpu<'_>) -> Result<()> {
    let capture: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/small-velocity.json"
    )))?;
    for (key, name) in [(0, "low_c"), (24, "middle_c")] {
        for (travel, velocity) in [(100, 13), (10, 88), (1, 127)] {
            verify_strike(cpu, key, travel, velocity)?;
        }
        // Replay device-reported intervals, independent of host polling latency.
        let measured = capture["initial_test"][name].as_array().unwrap();
        assert!(!measured.is_empty());
        for strike in measured {
            verify_strike(
                cpu,
                key,
                u16::try_from(strike["travel_ms"].as_u64().unwrap())?,
                u8::try_from(strike["velocity"].as_u64().unwrap())?,
            )?;
        }
    }
    let report = read_status(cpu)?;
    assert_eq!(&report[16..24], &((1u64 << 24) | 1).to_le_bytes());
    assert_eq!(&report[24..32], &[0; 8]);
    Ok(())
}

fn verify_strike(cpu: &mut Cpu<'_>, key: u8, travel: u16, velocity: u8) -> Result<()> {
    music::contacts(cpu, key, true, false)?;
    ticks(cpu, usize::from(travel))?;
    assert!(drain(cpu)?.is_empty());
    music::contacts(cpu, key, true, true)?;
    ticks(cpu, 1)?;
    let [lo, hi] = travel.to_le_bytes();
    assert_eq!(drain(cpu)?, [[0x90, 36 + key, velocity, 0, lo, hi]]);
    music::contacts(cpu, key, false, false)?;
    ticks(cpu, 2)?;
    assert_eq!(drain(cpu)?, [[0x80, 36 + key, 0, 0, 0, 0]]);
    Ok(())
}

fn verify_backlog(cpu: &mut Cpu<'_>) -> Result<()> {
    // Simulate long foreground work. All contacts must retain their acquisition time.
    music::contacts(cpu, 24, true, false)?;
    for _ in 0..10 {
        interrupt::tick_without_service(cpu)?;
    }
    music::contacts(cpu, 24, true, true)?;
    interrupt::tick_without_service(cpu)?;
    interrupt::service(cpu)?;
    assert_eq!(drain(cpu)?, [[0x90, 60, 88, 0, 10, 0]]);
    music::contacts(cpu, 24, false, false)?;
    ticks(cpu, 2)?;
    assert_eq!(drain(cpu)?.len(), 1);
    for _ in 0..17 {
        interrupt::tick_without_service(cpu)?;
    }
    interrupt::service(cpu)?;
    assert_eq!(&exchange(cpu, EVENTS, false)?[10..12], &1u16.to_le_bytes());
    Ok(())
}

pub(super) fn verify_stall(cpu: &mut Cpu<'_>) -> Result<()> {
    start(cpu)?;
    let before = read_status(cpu)?;
    cpu.get_data_mut().row_clock.stalled = true;
    ticks(cpu, 1)?;
    let after = read_status(cpu)?;
    assert_eq!(&after[8..10], &1u16.to_le_bytes());
    assert_eq!(&after[10..], &before[10..]);
    assert!(drain(cpu)?.is_empty());
    exchange(cpu, HELLO, false)?;
    Ok(())
}

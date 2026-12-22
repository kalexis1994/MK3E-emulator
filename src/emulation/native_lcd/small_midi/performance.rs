//! Drive real IRQ handlers and consume only RF replies. Never inject decoded events.
use super::*;
#[path = "../../../../native-firmware/src/performance_protocol.rs"]
#[allow(dead_code)]
pub(super) mod protocol;
use protocol::*;
mod adc;
#[path = "../../../../native-firmware/src/control_protocol.rs"]
mod control_protocol;
mod controls;
mod refresh;
#[allow(dead_code)]
#[path = "../../../../native-firmware/src/refresh_protocol.rs"]
mod refresh_protocol;
fn controls_profile() -> bool {
    matches!(
        option_env!("RF_SMALL_MIDI"),
        Some("controls" | "refresh" | "stream" | "dma")
    )
}
mod row_settling;
mod timing;
pub(in crate::emulation::native_lcd) use adc::Adc;
pub(in crate::emulation::native_lcd) use timing::RowClock;

pub(super) fn selected() -> bool {
    matches!(
        option_env!("RF_SMALL_MIDI"),
        Some("performance" | "velocity" | "controls" | "refresh" | "stream" | "dma")
    )
}

pub(super) fn capabilities() -> &'static [u8] {
    if option_env!("RF_SMALL_MIDI") == Some("dma") {
        refresh_protocol::DMA_CAPABILITIES
    } else if option_env!("RF_SMALL_MIDI") == Some("stream") {
        refresh_protocol::STREAM_CAPABILITIES
    } else if option_env!("RF_SMALL_MIDI") == Some("refresh") {
        refresh_protocol::CAPABILITIES
    } else if controls_profile() {
        control_protocol::CAPABILITIES
    } else if timing::selected() {
        timing::protocol::CAPABILITIES
    } else {
        CAPABILITIES
    }
}

fn ticks(cpu: &mut Cpu<'_>, count: usize) -> Result<()> {
    for _ in 0..count {
        interrupt::tick(cpu)?;
    }
    Ok(())
}

pub(super) fn start(cpu: &mut Cpu<'_>) -> Result<()> {
    assert_eq!(exchange(cpu, HELLO, false)?, capabilities());
    let settings = Thresholds {
        attack: 160,
        release: 64,
    };
    assert_eq!(
        exchange(cpu, &settings.packet(), false)?,
        b"RF\x01\x0f\x05\0\xa0\0\x40\0\0"
    );
    ticks(cpu, 1)
}

fn drain(cpu: &mut Cpu<'_>) -> Result<Vec<[u8; 6]>> {
    let mut events = Vec::new();
    loop {
        let reply = exchange(cpu, EVENTS, false)?;
        assert_eq!(reply[3], 21);
        assert_eq!(&reply[10..12], &[0, 0]);
        let (records, tail) = reply[12..].as_chunks::<6>();
        assert!(tail.is_empty());
        events.extend_from_slice(records);
        if records.len() < 4 {
            return Ok(events);
        }
    }
}

fn verify_individual_keys(cpu: &mut Cpu<'_>) -> Result<()> {
    for key in 0..61 {
        music::contacts(cpu, key, true, false)?;
        ticks(cpu, 1)?;
        let first = exchange(cpu, CONTACTS, false)?;
        assert_eq!(&first[10..18], &(1u64 << key).to_le_bytes());
        assert_eq!(&first[18..], &[0; 18]);
        music::contacts(cpu, key, true, true)?;
        ticks(cpu, 1)?;
        let held = exchange(cpu, CONTACTS, false)?;
        assert_eq!(&held[18..26], &first[10..18]);
        assert_eq!(&held[26..34], &first[10..18]);
        music::contacts(cpu, key, true, false)?;
        ticks(cpu, 1)?;
        music::contacts(cpu, key, false, false)?;
        ticks(cpu, 2)?;
        assert_eq!(
            drain(cpu)?,
            [[0x90, key + 36, 127, 3, 1, 0], [0x80, key + 36, 0, 0, 0, 0]]
        );
    }
    Ok(())
}

fn verify_chord(cpu: &mut Cpu<'_>) -> Result<()> {
    use music::contacts;
    for key in 0..61 {
        contacts(cpu, key, true, false)?;
    }
    ticks(cpu, 10)?;
    let first = exchange(cpu, CONTACTS, false)?;
    assert_eq!(&first[10..18], &((1u64 << 61) - 1).to_le_bytes());
    assert_eq!(&first[18..], &[0; 18]);
    for key in 0..61 {
        contacts(cpu, key, true, true)?;
    }
    ticks(cpu, 1)?;
    let held = exchange(cpu, CONTACTS, false)?;
    assert_eq!(&held[18..26], &first[10..18]);
    assert_eq!(&held[26..34], &first[10..18]);
    let chord = drain(cpu)?;
    assert_eq!(chord.len(), 61);
    for (key, event) in chord.iter().enumerate() {
        let velocity = if matches!(key % 12, 1 | 3 | 6 | 8 | 10) {
            74
        } else {
            88
        };
        assert_eq!(*event, [0x90, 36 + key as u8, velocity, 0, 10, 0]);
        contacts(cpu, key as u8, false, false)?;
    }
    ticks(cpu, 1)?;
    assert!(drain(cpu)?.is_empty());
    ticks(cpu, 1)?;
    let releases = drain(cpu)?;
    assert_eq!(releases.len(), 61);
    for (key, event) in releases.iter().enumerate() {
        assert_eq!(*event, [0x80, 36 + key as u8, 0, 0, 0, 0]);
    }
    for (elapsed, velocity) in [(4, 115), (30, 36)] {
        contacts(cpu, 24, true, false)?;
        ticks(cpu, elapsed)?;
        contacts(cpu, 24, true, true)?;
        ticks(cpu, 1)?;
        assert_eq!(drain(cpu)?, [[0x90, 60, velocity, 0, elapsed as u8, 0]]);
        contacts(cpu, 24, false, false)?;
        ticks(cpu, 2)?;
        assert_eq!(drain(cpu)?.len(), 1);
    }
    Ok(())
}

fn verify_pads(cpu: &mut Cpu<'_>) -> Result<()> {
    cpu.get_data_mut().adc.channels = [159; 8];
    ticks(cpu, 5)?;
    assert!(drain(cpu)?.is_empty());
    cpu.get_data_mut().adc.channels = [320, 640, 960, 1280, 2560, 2240, 1920, 1600];
    ticks(cpu, 1)?;
    let raw = exchange(cpu, PADS, false)?;
    for (i, sample) in raw[10..26].chunks_exact(2).enumerate() {
        assert_eq!(sample, (320 * (i as u16 + 1)).to_le_bytes());
    }
    cpu.get_data_mut().adc.channels = [96; 8];
    ticks(cpu, 3)?;
    let pressed = drain(cpu)?;
    assert_eq!(pressed.len(), 8);
    for (index, event) in pressed.into_iter().enumerate() {
        let peak = (320u16 * (index as u16 + 1)).to_le_bytes();
        assert_eq!(
            event,
            [
                0x99,
                [40, 41, 42, 43, 36, 37, 38, 39][index],
                10 * (index as u8 + 1),
                0,
                peak[0],
                peak[1]
            ]
        );
    }
    let pads = exchange(cpu, PADS, false)?;
    assert_eq!(&pads[26..34], &[3; 8]);
    assert_eq!(&pads[34..], &[255, 0]);
    cpu.get_data_mut().adc.channels = [0; 8];
    ticks(cpu, 2)?;
    let released = drain(cpu)?;
    assert_eq!(released.len(), 8);
    for (index, event) in released.into_iter().enumerate() {
        assert_eq!(event, [0x89, PAD_NOTES[index], 0, 0, 0, 0]);
    }
    Ok(())
}

fn verify_recovery(cpu: &mut Cpu<'_>) -> Result<()> {
    // An inverted contact sequence must be released before a new strike.
    music::contacts(cpu, 0, false, true)?;
    ticks(cpu, 1)?;
    music::contacts(cpu, 0, true, true)?;
    ticks(cpu, 1)?;
    music::contacts(cpu, 0, false, false)?;
    ticks(cpu, 2)?;
    assert!(drain(cpu)?.is_empty());

    cpu.get_data_mut().adc.channels[7] = 4095;
    ticks(cpu, 4)?;
    assert_eq!(drain(cpu)?, [[0x99, 36, 127, 0, 255, 15]]);
    cpu.get_data_mut().adc.stalled = true;
    ticks(cpu, 2)?;
    assert_eq!(exchange(cpu, PADS, false)?[35], 2);
    assert_eq!(drain(cpu)?, [[0x89, 36, 0, 1, 0, 0]]);
    music::contacts(cpu, 0, true, true)?;
    ticks(cpu, 1)?;
    assert_eq!(drain(cpu)?, [[0x90, 36, 127, 0, 0, 0]]);
    music::contacts(cpu, 0, false, false)?;
    ticks(cpu, 1)?;
    music::contacts(cpu, 0, true, true)?;
    ticks(cpu, 1)?;
    assert!(drain(cpu)?.is_empty());
    music::contacts(cpu, 0, false, false)?;
    ticks(cpu, 2)?;
    assert_eq!(drain(cpu)?, [[0x80, 36, 0, 0, 0, 0]]);
    cpu.get_data_mut().adc.stalled = false;
    cpu.get_data_mut().adc.channels = [0; 8];
    Ok(())
}

pub(super) fn verify(cpu: &mut Cpu<'_>, stall_dma: bool) -> Result<()> {
    adc::install(cpu)?;
    if timing::selected() {
        timing::install(cpu)?;
    }
    let reject = b"RF\x01\xff\0\0";
    assert_eq!(exchange(cpu, CONTACTS, false)?, reject);
    exchange(cpu, HELLO, false)?;
    assert_eq!(
        exchange(
            cpu,
            &Thresholds {
                attack: 60,
                release: 64
            }
            .packet(),
            false
        )?,
        reject
    );
    start(cpu)?;
    verify_individual_keys(cpu)?;
    verify_chord(cpu)?;
    verify_pads(cpu)?;
    verify_recovery(cpu)?;
    if controls_profile() {
        controls::verify(cpu)?;
        if matches!(
            option_env!("RF_SMALL_MIDI"),
            Some("refresh" | "stream" | "dma")
        ) {
            refresh::verify(cpu)?;
        }
    }
    if timing::selected() {
        timing::verify(cpu)?;
    } else {
        row_settling::compare(cpu)?;
    }
    start(cpu)?;
    for closed in [true, false, true] {
        for key in 0..61 {
            music::contacts(cpu, key, closed, closed)?;
        }
        ticks(cpu, 2)?;
    }
    assert_eq!(&exchange(cpu, EVENTS, false)?[10..12], &55u16.to_le_bytes());
    start(cpu)?;
    assert!(drain(cpu)?.is_empty());
    let scans = cpu.get_data().scans;
    exchange(cpu, HELLO, false)?;
    ticks(cpu, 2)?;
    assert_eq!(cpu.get_data().scans, scans);
    assert_eq!(exchange(cpu, EVENTS, false)?, reject);
    start(cpu)?;
    enumerate(cpu)?;
    ticks(cpu, 1)?;
    assert_eq!(exchange(cpu, CONTACTS, false)?, reject);
    if matches!(option_env!("RF_SMALL_MIDI"), Some("stream" | "dma")) {
        super::redraw_cost::verify(cpu, stall_dma)?;
    }
    if timing::selected() {
        timing::verify_stall(cpu)?;
    }
    Ok(())
}

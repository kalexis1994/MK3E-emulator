use anyhow::Result;
use keylab61_lab::{
    emulation::{Gesture, Instrument, PanelButton},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use serde::Deserialize;
use std::path::PathBuf;

fn daw_program() -> Result<Instrument> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let mut keyboard = Instrument::power_on(&ApplicationImage::open(&path)?)?;
    keyboard.advance_scans(370)?;
    keyboard.connect_usb()?;
    keyboard.perform(Gesture::Press {
        button: PanelButton::Program,
        milliseconds: 100,
    })?;
    keyboard.take_usb_transfers();
    Ok(keyboard)
}

fn messages(keyboard: &mut Instrument) -> Vec<[u8; 3]> {
    let mut result = Vec::new();
    for transfer in keyboard.take_usb_transfers() {
        assert_eq!(transfer.endpoint, 0x81);
        for event in transfer.bytes.chunks_exact(4) {
            assert_eq!(event[0], 11);
            result.push([event[1], event[2], event[3]]);
        }
    }
    result
}

#[derive(Deserialize)]
struct PhysicalTurn {
    microseconds: u64,
    bytes: [u8; 3],
}

#[test]
fn daw_knobs_match_the_physical_sweep() -> Result<()> {
    let mut keyboard = daw_program()?;
    compare_knob_turns(&mut keyboard, include_str!("fixtures/daw-knobs.json"), 100)?;
    // The second recording starts with the same nine CC values, after an idle interval.
    keyboard.advance_scans(210)?;
    compare_knob_turns(&mut keyboard, include_str!("fixtures/daw-burst.json"), 66)
}

fn compare_knob_turns(keyboard: &mut Instrument, fixture: &str, count: usize) -> Result<()> {
    let mut capture: Vec<PhysicalTurn> = serde_json::from_str(fixture)?;
    // The second sweep also moved fader 6 (CC 110).
    capture.retain(|turn| turn.bytes[1] != 110);
    assert_eq!(capture.len(), count);
    let mut previous = capture[0].microseconds;
    let mut seen = [false; 9];
    let mut expected = Vec::new();
    for turn in capture {
        // Infer one positive turn per message. A turn requires two scans.
        // Only the control and spacing drive the replay, never the CC value.
        let gap = turn.microseconds - previous;
        let scans = gap.div_ceil(10000).max(2) as u32;
        keyboard.advance_scans(scans - 2)?;
        let number = turn.bytes[1] - 95;
        seen[usize::from(number) - 1] = true;
        keyboard.turn_knob(number, 1)?;
        keyboard.advance_scans(2)?;
        previous = turn.microseconds;
        expected.push(turn.bytes);
    }
    keyboard.advance_scans(10)?;
    assert!(seen.iter().all(|&value| value));
    assert!(keyboard.take_encoder_rejections().is_empty());
    assert_eq!(messages(keyboard), expected);
    Ok(())
}

#[test]
fn the_tenth_distinct_encoder_waits_for_a_history_slot() -> Result<()> {
    for delayed in [9, 1] {
        let mut keyboard = daw_program()?;
        keyboard.turn_encoder(1);
        keyboard.advance_scans(2)?;
        for knob in (1..=9).filter(|n| *n != delayed) {
            keyboard.turn_knob(knob, 1)?;
            keyboard.advance_scans(2)?;
        }
        keyboard.advance_scans(8)?;
        messages(&mut keyboard);
        assert!(keyboard.take_encoder_rejections().is_empty());
        keyboard.turn_knob(delayed, 1)?;
        keyboard.advance_scans(2)?;
        let blocked = keyboard.take_encoder_rejections();
        assert_eq!(blocked.len(), 2);
        for rejection in &blocked {
            assert_eq!(rejection.control_id, 0x41 + u16::from(delayed));
            assert_eq!(rejection.occupied[0].control_id, 0x41);
            assert!(
                rejection
                    .occupied
                    .iter()
                    .all(|slot| slot.control_id != rejection.control_id && slot.inactive_ms < 2000)
            );
        }
        assert!(messages(&mut keyboard).is_empty());
        let since_oldest = blocked[1].occupied[0].inactive_ms;
        keyboard.advance_scans((2000 - since_oldest) / 10 - 1)?;
        keyboard.turn_knob(delayed, 1)?;
        keyboard.advance_scans(2)?;
        let boundary = keyboard.take_encoder_rejections();
        assert_eq!(boundary.len(), 1);
        assert_eq!(boundary[0].occupied[0].inactive_ms, 2000);
        keyboard.turn_knob(delayed, 1)?;
        keyboard.advance_scans(8)?;
        assert!(keyboard.take_encoder_rejections().is_empty());
        assert!(
            messages(&mut keyboard)
                .iter()
                .any(|msg| msg[..2] == [176, 95 + delayed])
        );
    }
    Ok(())
}

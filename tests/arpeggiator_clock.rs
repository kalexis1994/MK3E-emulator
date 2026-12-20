use anyhow::Result;
use keylab61_lab::{
    emulation::{Gesture, Instrument},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

fn verify_phrase(
    events: &[(u32, u8)],
    expected_notes: &[u8],
    interval: std::ops::RangeInclusive<u32>,
) {
    assert_eq!(
        events.iter().map(|&(_, note)| note).collect::<Vec<_>>(),
        expected_notes
    );
    for pair in events.windows(2) {
        assert!(
            interval.contains(&(pair[1].0 - pair[0].0)),
            "Timing mismatch: {pair:?}"
        );
    }
}

#[test]
fn arpeggio_follows_internal_then_external_clock_and_releases_keys() -> Result<()> {
    let package = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let mut keyboard = Instrument::power_on(&ApplicationImage::open(&package)?)?;
    let script: Vec<Gesture> = serde_json::from_str(include_str!("../examples/arp-clock.json"))?;
    let mut held = None;
    let mut external = false;
    let mut pulses = 0;
    let mut internal_notes = Vec::new();
    let mut synchronized_notes = Vec::new();
    let mut released = false;
    for gesture in script {
        let clock = matches!(gesture, Gesture::ClockPulses { .. });
        external |= clock;
        released |= matches!(gesture, Gesture::KeyUp { .. });
        let previous = keyboard.elapsed_ms();
        keyboard.perform(gesture)?;
        if clock {
            assert_eq!(keyboard.elapsed_ms() - previous, 2000);
        }
        for transfer in keyboard.take_usb_transfers() {
            if transfer.endpoint == 2 {
                if transfer.bytes == [15, 248, 0, 0] {
                    pulses += 1;
                }
                continue;
            }
            for event in transfer.bytes.chunks_exact(4) {
                match event {
                    [9, 0x90, note, 88] => {
                        assert!(!released);
                        assert_eq!(held.replace(*note), None, "Overlapping arpeggio voices");
                        if !external {
                            internal_notes.push((transfer.scan, *note));
                        } else if clock {
                            synchronized_notes.push((transfer.scan, *note));
                        }
                    }
                    [8, 0x80, note, _] => assert_eq!(held.take(), Some(*note)),
                    _ => panic!("Unexpected arpeggio output {event:?}"),
                }
            }
        }
    }
    assert_eq!(pulses, 72);
    verify_phrase(&internal_notes, &[60, 64, 60, 64], 32..=34);
    verify_phrase(&synchronized_notes, &[60, 64, 60, 64, 60], 43..=46);
    assert_eq!(held, None);
    assert!(
        keyboard
            .perform(Gesture::ClockPulses { count: 1, bpm: 0 })
            .is_err()
    );
    Ok(())
}

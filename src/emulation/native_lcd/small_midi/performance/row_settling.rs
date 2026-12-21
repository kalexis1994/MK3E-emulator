//! Test one explanation for the physical 0.0.12 traces without modifying the guest.
//! The preceding selected row may still pull a column low when the next row is read.
use super::*;

fn sample_with_residual(cpu: &mut Cpu<'_>, key: u8, second_closed: bool) -> Result<()> {
    music::contacts(cpu, key, true, second_closed)?;
    let actual = cpu.get_data().contacts;
    let mut previous = actual;
    previous.rotate_right(1);
    for (level, residual) in cpu.get_data_mut().contacts.iter_mut().zip(previous) {
        *level |= residual;
    }
    let result = ticks(cpu, 1);
    cpu.get_data_mut().contacts = actual;
    result
}

fn masks(reply: &[u8]) -> [u64; 3] {
    std::array::from_fn(|index| {
        let start = 10 + index * 8;
        u64::from_le_bytes(reply[start..start + 8].try_into().unwrap())
    })
}

pub(super) fn compare(cpu: &mut Cpu<'_>) -> Result<()> {
    let evidence: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/small-performance.json"
    )))?;
    let physical = &evidence["keybed"];
    let extras = physical["extra_first_contact_by_key"].as_array().unwrap();
    assert_eq!(extras.len(), 61);
    start(cpu)?;
    for (key, extra) in (0u8..61).zip(extras) {
        let bit = 1u64 << key;
        // With only contact A closed, the observed B is already low.
        sample_with_residual(cpu, key, false)?;
        let onset = exchange(cpu, CONTACTS, false)?;
        assert_eq!(masks(&onset), [bit; 3]);
        assert_eq!(drain(cpu)?, [[0x90, key + 36, 127, 0, 0, 0]]);
        // Once B closes, its residual appears on the following group's A.
        sample_with_residual(cpu, key, true)?;
        let full = exchange(cpu, CONTACTS, false)?;
        let additional = extra.as_u64().map_or(0, |n| 1u64 << (n - 1));
        assert_eq!(masks(&full), [bit | additional, bit, bit]);
        music::contacts(cpu, key, false, false)?;
        ticks(cpu, 2)?;
        assert_eq!(drain(cpu)?, [[0x80, key + 36, 0, 0, 0, 0]]);
    }

    // The low C did not sound in the slow trial. A residual alone predicts
    // a note, as shown above. A B-only sample BEFORE the first host snapshot
    // would block that attack. That intermediate sample was not observed.
    for (key, trial) in [(24, "slow_middle_c"), (0, "slow_low_c")] {
        if key == 0 {
            music::contacts(cpu, key, false, true)?;
            ticks(cpu, 1)?;
        }
        let snapshots = physical[trial]["snapshots"].as_array().unwrap();
        assert_eq!(snapshots.len(), 4);
        for (phase, snapshot) in snapshots.iter().enumerate() {
            if phase < 3 {
                sample_with_residual(cpu, key, phase == 1)?;
            } else {
                music::contacts(cpu, key, false, false)?;
                ticks(cpu, 2)?;
            }
            let expected = ["first", "second", "down"]
                .map(|name| u64::from_str_radix(snapshot[name].as_str().unwrap(), 16).unwrap());
            assert_eq!(masks(&exchange(cpu, CONTACTS, false)?), expected);
        }
        let events = drain(cpu)?;
        assert_eq!(events.len(), if key == 0 { 0 } else { 2 });
    }
    Ok(())
}

//! Host-paced D+ experiment in Unicorn. No physical USB or guest timer.
use super::*;

// Each pair of transitions produces a short or long connection interval.
// Vary the gaps too, so a periodic reconnect cannot match the whole proposal.
const INTERVALS_US: [u32; 9] = [
    30_000, 250_000, 60_000, 350_000, 30_000, 250_000, 30_000, 350_000, 60_000,
];

pub(super) fn simulate(cpu: &mut Cpu<'_>) -> Result<Value> {
    if word(cpu, USB + 0x58)? & 0x8000 != 0 {
        ensure!(pullup(cpu, false)?, "Cannot establish detached baseline");
    }
    let mut time = 0;
    let mut events = Vec::new();
    for index in 0..=INTERVALS_US.len() {
        let target = index % 2 == 0;
        let before = word(cpu, USB + 0x58)?;
        ensure!(pullup(cpu, target)?, "Pull-up request rejected");
        let after = word(cpu, USB + 0x58)?;
        let connected = after & 0x8000 != 0;
        ensure!(
            before ^ after == 0x8000 && connected == target,
            "Missing D+ transition"
        );
        events.push(json!({"event":"port","time":time,"connected":connected,"changed":true}));
        if let Some(interval) = INTERVALS_US.get(index) {
            time += interval;
        }
    }
    Ok(json!({
        "source":"unicorn", "timing":"synthetic_us", "events":events,
        "physical_marker_verified":false, "application_entered":null
    }))
}

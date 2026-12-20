//! Record which translated block entries each gesture reaches, including
//! the initial boot. A block entry is not necessarily a function boundary.
use anyhow::{Context, Result};
use keylab61_lab::{
    emulation::{Gesture, Instrument},
    firmware::{ApplicationImage, routines::ROUTINES},
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

#[derive(Serialize)]
struct Observation {
    gesture: Option<Gesture>,
    elapsed_ms: u64,
    lcd_frame: u64,
    block_entries: usize,
    first_seen_in_session: Vec<String>,
}

fn observe(
    instrument: &mut Instrument,
    gesture: Option<Gesture>,
    seen: &mut BTreeSet<u64>,
) -> Observation {
    let entries = instrument.take_block_entries();
    let first_seen_in_session = entries
        .iter()
        .filter(|address| seen.insert(**address))
        .map(|address| format!("0x{address:08X}"))
        .collect();
    Observation {
        gesture,
        elapsed_ms: instrument.elapsed_ms(),
        lcd_frame: instrument.frame_number(),
        block_entries: entries.len(),
        first_seen_in_session,
    }
}

pub fn run(image: &ApplicationImage, scripts: &[PathBuf], output: &Path) -> Result<()> {
    let mut union = BTreeSet::new();
    let mut sessions = Vec::new();
    for path in scripts {
        let gestures = crate::panel_replay::load(path)?;
        let mut instrument = Instrument::power_on_with_survey(image)?;
        let mut seen = BTreeSet::new();
        let mut observations = vec![observe(&mut instrument, None, &mut seen)];
        for (index, gesture) in gestures.into_iter().enumerate() {
            instrument
                .perform(gesture.clone())
                .with_context(|| format!("{} gesture {}", path.display(), index + 1))?;
            observations.push(observe(&mut instrument, Some(gesture), &mut seen));
        }
        println!("{}   {} distinct block entries", path.display(), seen.len());
        sessions.push(serde_json::json!({"script":path,"block_entries":seen.len(),"observations":observations}));
        union.extend(seen);
    }
    let observed: Vec<_> = ROUTINES
        .iter()
        .filter(|routine| union.contains(&routine.address))
        .collect();
    let unobserved: Vec<_> = ROUTINES
        .iter()
        .filter(|routine| !union.contains(&routine.address))
        .collect();
    println!(
        "Total {} distinct entries, {} registered addresses reached",
        union.len(),
        observed.len()
    );
    crate::output_files::write_json(
        output,
        "survey.json",
        &serde_json::json!({
            "member":image.member_name,"block_entries":union.len(),"observed_named_entries":observed,
            "unobserved_named_entries":unobserved,"sessions":sessions
        }),
    )
}

use anyhow::Result;
use keylab61_lab::{
    emulation::check_port_pulse,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

#[test]
fn linked_probe_emits_the_finite_signature_after_recording_entry() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let report = check_port_pulse(&ApplicationImage::open(&path)?)?;
    assert_eq!(report["entry_before_mmio"], true);
    assert_eq!(report["successful_runs"], 8);
    assert_eq!(report["ends_detached"], true);
    assert!(report["application_entered"].is_null());
    let edges = report["events"].as_array().unwrap();
    assert_eq!(edges.len(), 10);
    let durations: Vec<_> = edges
        .chunks_exact(2)
        .map(|pair| {
            assert_eq!(pair[0]["connected"], true);
            assert_eq!(pair[1]["connected"], false);
            pair[1]["time"].as_u64().unwrap() - pair[0]["time"].as_u64().unwrap()
        })
        .collect();
    assert_eq!(durations, [30000, 60000, 30000, 30000, 60000]);
    Ok(())
}

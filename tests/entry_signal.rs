use anyhow::Result;
use keylab61_lab::{
    emulation::check_entry_signal,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

#[test]
fn independent_pad_signal_matches_stock_without_claiming_handoff() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let report = check_entry_signal(&ApplicationImage::open(&path)?)?;
    assert_eq!(report["entry_emulation"]["successful_runs"], 8);
    assert_eq!(report["entry_emulation"]["frames_per_run"], 6);
    assert_eq!(
        report["stock_emulation"]["verified_grb_bits_per_frame"],
        864
    );
    for key in [
        "loader_present",
        "flash_ready",
        "physical_handoff_confirmed",
    ] {
        assert_eq!(report[key], false);
    }
    Ok(())
}

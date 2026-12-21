use anyhow::Result;
use keylab61_lab::{
    emulation::check_usb_entry,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

#[test]
fn entry_probe_answers_without_irq_or_display() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let report = check_usb_entry(&ApplicationImage::open(&path)?)?;
    assert_eq!(report["version"], "0.0.5");
    assert_eq!(report["successful_runs"], 8);
    assert_eq!(report["reads_per_run"], 3);
    assert_eq!(report["clock_timeout_keeps_detached"], true);
    assert_eq!(report["physical_handoff_confirmed"], false);
    assert_eq!(report["loader_present"], false);
    Ok(())
}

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
    let trial: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/usb-entry-trial.json"))?;
    assert_eq!(report["payload_sha256"], trial["package"]["payload_sha256"]);
    let comparison = &report["reset_comparison"];
    assert_eq!(comparison["after_usb_reset"][0], "RF05-01-02-00-0003");
    assert_eq!(comparison["after_fresh_entry"], comparison["before"]);
    assert_eq!(comparison["before"][0], "RF05-01-02-00-0001");
    assert!(comparison["hardware_reset_observed"].is_null());
    assert_eq!(report["clock_timeout_keeps_detached"], true);
    assert_eq!(report["physical_handoff_confirmed"], false);
    assert_eq!(report["loader_present"], false);
    Ok(())
}

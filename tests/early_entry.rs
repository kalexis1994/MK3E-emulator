use anyhow::Result;
use keylab61_lab::{
    emulation::check_early_entry,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

#[test]
fn early_entry_is_observable_with_only_flash_and_sram() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let report = check_early_entry(&ApplicationImage::open(&path)?)?;
    assert_eq!(report["version"], "0.0.6");
    assert_eq!(report["successful_runs"], 8);
    assert_eq!(report["checkpoints"]["record_address"], "0x20000004");
    let trace = &report["first_run_trace"];
    assert_eq!(trace["instruction_pcs"].as_array().unwrap().len(), 24);
    let writes = trace["writes"].as_array().unwrap();
    assert_eq!(writes.len(), 9);
    assert_eq!(writes[0]["address"], "0x20000020");
    assert_eq!(writes[0]["value"], "0x00000000");
    assert_eq!(writes[8]["address"], "0x20000020");
    assert_eq!(writes[8]["value"], "0x454e4f44");
    for run in report["runs"].as_array().unwrap() {
        assert_eq!(run["r6"], 6);
        let active_stack = if run["control"] == 0 { "msp" } else { "psp" };
        assert_eq!(run["sp"], run[active_stack]);
    }
    assert_eq!(report["stale_record_controls"][0]["observed"], "unobserved");
    assert_eq!(report["stale_record_controls"][3]["observed"], "committed");
    assert_eq!(report["previous_builds"][2]["blocked_write"], "0xe000e010");
    assert_eq!(report["loader_present"], false);
    assert_eq!(report["physical_execution"], serde_json::Value::Null);
    assert_eq!(report["physical_handoff_confirmed"], false);
    assert_eq!(report["flash_ready"], false);
    Ok(())
}

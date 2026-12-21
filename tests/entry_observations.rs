use anyhow::Result;
use keylab61_lab::{
    emulation::inspect_entry_observations,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use serde_json::Value;
use std::path::PathBuf;

#[test]
fn first_step_and_normal_enumeration_have_separate_observation_limits() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let result = inspect_entry_observations(&ApplicationImage::open(&path)?)?;
    let control = &result["logo_direct_boot"];
    let physical: Value = serde_json::from_str(include_str!("fixtures/physical-usb.json"))?;
    assert_eq!(control["initial_display_bytes_changed"], 99);
    assert_eq!(control["same_display_after_identity"], true);
    assert_eq!(control["configuration_bytes"], 215);
    assert_eq!(control["identity_reply"], physical["identity"]);
    assert_eq!(control["loader_executed"], false);
    assert_eq!(control.get("physical_trial_entry"), Some(&Value::Null));
    let entry = &result["first_instruction"];
    let diagnostics = entry["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 5);
    for trial in diagnostics {
        let runs = trial["runs"].as_array().unwrap();
        assert_eq!(runs.len(), 2);
        for (mask, run) in runs.iter().enumerate() {
            assert_eq!(run["initial_primask"], mask);
            assert_eq!(run["non_flash_data_accesses"], 0);
            assert_ne!(run["entry_pc"], run["next_pc"]);
            if trial["matches_trial_payload"] == true {
                match trial["version"].as_str().unwrap() {
                    "0.0.3" | "0.0.4" | "0.0.8" => assert_eq!(run["final_primask"], 1),
                    "0.0.5" => assert_eq!(run["after"]["r0"], mask),
                    "0.0.7" => assert_eq!(run["after"]["r6"], 7),
                    _ => panic!("Unexpected trial"),
                }
            }
        }
    }
    for run in entry["stock"].as_array().unwrap() {
        assert_eq!(run["flash_data_reads"], 1);
        assert_eq!(run["non_flash_data_accesses"], 0);
        assert_ne!(run["before"]["r0"], run["after"]["r0"]);
    }
    let stock = &result["stock_reset_flags"];
    assert_eq!(stock["lcd_transfers"], 58);
    assert_eq!(stock["normal_usb_matches_capture"], true);
    let cases = stock["isolated_flags"].as_array().unwrap();
    assert_eq!(cases.len(), 7);
    for (index, case) in cases.iter().enumerate() {
        assert_eq!(case["initial_csr"], 1u32 << (index + 25));
        assert_eq!(case["final_csr"], case["initial_csr"]);
        assert_eq!(case["csr_reads"], 0);
        assert_eq!(case["csr_writes"], 0);
        assert_eq!(case["iwdg_writes"], 0);
        assert_eq!(case["wwdg_writes"], 0);
        assert!(case["control_clock_reads"].as_u64().unwrap() > 0);
        assert!(case["control_clock_writes"].as_u64().unwrap() > 0);
        assert_eq!(case["same_lcd"], true);
        assert_eq!(case["same_usb"], true);
    }
    assert_eq!(result.get("physical_application_entry"), Some(&Value::Null));
    assert_eq!(result.get("physical_reset_cause"), Some(&Value::Null));
    Ok(())
}

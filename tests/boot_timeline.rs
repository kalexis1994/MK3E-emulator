use anyhow::Result;
use keylab61_lab::{
    emulation::boot_timeline,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use serde_json::{Value, json};
use std::path::PathBuf;

#[test]
fn stock_startup_and_controlled_interruptions_have_distinct_execution_paths() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let report = boot_timeline(&ApplicationImage::open(&path)?)?;
    let stock = &report["stock"];
    assert_eq!(stock["copied_words"], 1434);
    assert_eq!(stock["cleared_words"], 12006);
    assert_eq!(stock["timer_entries"], 12);
    assert_eq!(stock["instructions"], 321158);
    let events = stock["events"].as_array().unwrap();
    let event = |name: &str| events.iter().find(|e| e["name"] == name).unwrap();
    assert_eq!(event("main")["instructions"], 150133);
    assert_eq!(event("clock_readback")["value"], 0x7012);
    assert_eq!(event("last_lcd_byte")["instructions"], 261678);
    assert_eq!(event("usb_clock_gate")["instructions"], 320493);
    assert!(
        events
            .iter()
            .any(|e| e["name"] == "enable_irq" && e["value"] == 256 && e["instructions"] == 320536)
    );
    assert_eq!(events.last().unwrap()["pc"], "08014814");
    assert_eq!(event("usb_pullup")["instructions"], stock["instructions"]);

    let estimates = &report["estimates"];
    assert_eq!(estimates["physical_timing_verified"], false);
    assert_eq!(estimates["replaced_delay_instructions"], 306);
    assert_eq!(estimates["spi_wire_only_us"], 526.75);
    assert_eq!(
        estimates["scenarios"][0]["including_delay_phase_envelope_us"],
        json!([22129.875, 24129.875])
    );
    assert_eq!(
        estimates["scenarios"][3]["cpu_outside_delays_us"],
        10148.59375
    );

    let recovered = &report["single_timeout"];
    assert_eq!(recovered["attached"], true);
    assert_eq!(recovered["timer_entries"], 15);
    assert_eq!(recovered["lcd_bytes"], 2107);
    let stopped = &report["double_timeout"];
    assert_eq!(stopped["attached"], false);
    assert_eq!(stopped["masked_error_loop"], "080081D0");
    assert_eq!(stopped["timer_entries"], 6);
    assert_eq!(stopped["lcd_bytes"], 0);
    assert_eq!(report["stalled_display"]["lcd_bytes"], 1);
    assert_eq!(report["stalled_display"]["attached"], false);

    let rf08 = &report["rf08"];
    assert_eq!(
        rf08["interrupted_replay"]["iterations_remaining"],
        (1 << 26) - 2048
    );
    assert_eq!(rf08["interrupted_replay"]["host_visible_marker"], false);
    assert_eq!(rf08["total_through_first_pullup"], 134232363);
    assert_eq!(rf08["first_pullup_from_synthetic_timer_ms"], 602);
    let minimum = rf08["loop_minimum_us_at_assumed_max_clock"]
        .as_u64()
        .unwrap();
    assert_eq!(minimum, 2097152);
    for (key, budget, remaining) in [
        ("first", 71_912_704, 31_152_514),
        ("repeat", 72_033_984, 31_091_874),
    ] {
        let window = &rf08["capture_windows"][key];
        assert_eq!(window["instruction_budget"], budget);
        assert_eq!(window["iterations_remaining"], remaining);
        assert_eq!(window["model_stop"], "register_only_loop");
        assert_eq!(window["uninterrupted_completion_before_profile"], false);
        assert_eq!(window.get("physical_application_entry"), Some(&Value::Null));
    }
    let first: Value = serde_json::from_str(include_str!("fixtures/entry-delay-trial.json"))?;
    let repeat: Value = serde_json::from_str(include_str!("fixtures/entry-delay-activity.json"))?;
    assert_eq!(rf08["payload_sha256"], first["package"]["payload_sha256"]);
    assert_eq!(report["loader_present"], false);
    assert_eq!(report.get("physical_application_entry"), Some(&Value::Null));
    for trial in [&first["diagnostic"], &repeat["diagnostic"]["transfer"]] {
        assert!(
            trial["initial_state_request_to_profile_us"]
                .as_u64()
                .unwrap()
                < minimum
        );
        assert_eq!(trial.get("application_entered"), Some(&Value::Null));
    }
    Ok(())
}

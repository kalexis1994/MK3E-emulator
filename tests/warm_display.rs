use anyhow::Result;
use keylab61_lab::{
    emulation::{check_stock_marker, check_warm_display},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::{collections::HashSet, path::PathBuf};

#[test]
fn warm_stripe_carries_entry_state_independently_of_usb() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let image = ApplicationImage::open(&path)?;
    let (preview, report) = check_warm_display(&image)?;
    assert_eq!(
        report["physical_application_entry"],
        serde_json::Value::Null
    );
    assert_eq!(report["flash_ready"], false);
    assert_eq!(report["usb_mapped"], false);
    assert_eq!(report["display_bytes"], 131);
    assert_eq!(report["sampling_edges"], 1048);
    let runs = report["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 8);
    let distinct: HashSet<_> = runs
        .iter()
        .map(|r| r["page_sha256"].as_str().unwrap())
        .collect();
    assert_eq!(distinct.len(), 4);
    for replay in runs {
        let steps = &replay["steps"];
        let sequence = [
            "first_command",
            "first_data",
            "first_half",
            "last_byte",
            "complete_page",
            "instructions",
        ]
        .map(|field| steps[field].as_u64().unwrap());
        assert!(sequence.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(sequence[0] < 512 && sequence[5] < 40000);
    }
    assert_eq!(report["quiet_controls"].as_array().unwrap().len(), 5);
    let interruptions = report["interrupted"].as_array().unwrap();
    assert_eq!(interruptions.len(), 5);
    assert_eq!(interruptions[3]["sampling_edges"], 1047);
    assert_eq!(interruptions[4]["sampling_edges"], 1048);
    assert_eq!(
        report["optical_controls"]["single_bit_corruptions_rejected"],
        1024
    );
    assert_eq!(report["optical_controls"]["stale_stripe_accepted"], false);
    assert_eq!(
        report["optical_controls"]["first_matching_pixel_prefix_bytes"],
        128
    );
    let (before, after, comparison) = check_stock_marker(&image)?;
    assert_eq!(
        comparison["stock"]["startup_frame_sha256"],
        "a6b0748d1480ae6745a905cdcc7669795aae3006186776389e6d1c3f64374309"
    );
    assert_eq!(comparison["instruction_entries"], 321158);
    assert_eq!(comparison["changed_spi_transfers"], serde_json::json!([37]));
    assert_eq!(comparison["changed_data_bytes"], 102);
    assert_eq!(comparison["ram_restored"], true);
    assert_eq!(comparison["same_instruction_path_until_pullup"], true);
    assert_eq!(comparison["primask_at_logo"], 0);
    assert_eq!(comparison["control_at_logo"], 0);
    assert_eq!(before.bytes()[128..], after.bytes()[128..]);
    assert_ne!(before.bytes()[..128], after.bytes()[..128]);
    assert_eq!(preview, after);
    Ok(())
}

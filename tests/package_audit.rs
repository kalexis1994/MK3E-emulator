use anyhow::Result;
use keylab61_lab::firmware::{ApplicationImage, DEFAULT_PACKAGE, package_audit};
use std::path::PathBuf;

#[test]
fn installed_package_reproduces_all_members_but_the_guest_is_virtual_only() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let image = ApplicationImage::open(&path)?;
    let audit = package_audit::inspect(&path, &image)?;
    assert_eq!(
        audit["archive"]["stock_round_trip"]["members_identical"],
        true
    );
    let archive = &audit["archive"];
    assert_eq!(archive["stock_round_trip"]["entire_zip_identical"], true);
    assert_eq!(
        archive["stock_round_trip"]["rebuilt_sha256"],
        archive["sha256"]
    );
    assert_eq!(audit["varying_header_offsets"], serde_json::json!([2, 63]));
    assert_eq!(
        audit["members"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|member| member["selected_61"] == true)
            .count(),
        1
    );
    assert_eq!(
        audit["shared_stock_application"]["startup"]["vector_slots_incompatible_with_reference_layout"],
        serde_json::json!([])
    );
    let guest = &audit["custom_guest"];
    let native = &audit["native_guest"];
    assert_eq!(native["flash_ready"], false);
    let loads = &native["elf_load_check"];
    assert_eq!(loads["file_backed_segments"], 3);
    assert_eq!(loads["covers_pre_application_region"], false);
    assert_eq!(loads["first_address"], "0x08007800");
    assert_eq!(loads["end_exclusive"], native["startup"]["end_exclusive"]);
    assert_eq!(native["page_span_below_storage"], true);
    assert_eq!(
        native["startup"]["vector_slots_incompatible_with_reference_layout"],
        serde_json::json!([])
    );
    assert_eq!(native["startup"]["matches_reference_stack"], true);
    let evidence = &audit["acceptance_evidence"];
    assert_eq!(evidence["bootloader_acceptance_of_native"], "unknown");
    assert_eq!(evidence["pre_application_bytes"], 30_720);
    assert_eq!(evidence["physical_write_protection_verified"], false);
    assert_eq!(evidence["erase_plan_verified"], false);
    assert_eq!(evidence["independent_loader_recovery_in_package"], false);
    assert_eq!(evidence["stock_erase_end_exclusive_2k"], "0x08037000");
    assert_eq!(evidence["stock_bytes_to_storage"], 1212);
    assert_eq!(guest["flash_ready"], false);
    assert_eq!(guest["startup"]["reset_in_image_and_thumb"], true);
    assert!(
        guest["startup"]["vector_slots_incompatible_with_reference_layout"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == 2)
    );
    Ok(())
}

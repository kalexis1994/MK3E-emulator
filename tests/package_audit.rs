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

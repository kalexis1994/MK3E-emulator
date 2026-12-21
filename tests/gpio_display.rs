use anyhow::Result;
use keylab61_lab::{
    emulation::check_gpio_display,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

#[test]
fn display_marker_is_reconstructed_from_gpio_alone() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let (_, report) = check_gpio_display(&ApplicationImage::open(&path)?)?;
    assert_eq!(report["version"], "0.0.4");
    assert_eq!(report["successful_runs"], 8);
    assert_eq!(report["sampling_edges"], 16_856);
    assert_eq!(
        report["screen_sha256"],
        "678bc11f9769c71618cddf0a035d9bce344a68e10e82a6b73ac20a7e956d1664"
    );
    assert_eq!(report["flash_ready"], false);
    assert_eq!(report["physical_handoff_confirmed"], false);
    Ok(())
}

use anyhow::Result;
use keylab61_lab::{
    emulation::{Gesture, Instrument, PanelButton},
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use std::path::PathBuf;

fn boot() -> Result<Instrument> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    Instrument::power_on(&ApplicationImage::open(&path)?)
}

#[test]
fn guest_restores_daw_program_and_bank_b_from_data_flash() -> Result<()> {
    let mut keyboard = boot()?;
    let session: Vec<Gesture> =
        serde_json::from_str(include_str!("../examples/remember-bank.json"))?;
    let mut pages = Vec::new();
    let mut replies = Vec::new();
    for gesture in session {
        keyboard.perform(gesture)?;
        pages.extend(keyboard.take_erased_pages());
        replies.extend(
            keyboard
                .take_usb_transfers()
                .into_iter()
                .filter(|p| p.endpoint == 0x81)
                .map(|p| p.bytes),
        );
    }
    // Exactly one erase after each change. The original firmware retries
    // a failed save every 400 ms, which would add extra entries here.
    assert_eq!(pages, [0x0803_e800; 2]);
    assert_eq!(
        replies[0],
        [
            4, 240, 0, 32, 4, 107, 127, 66, 4, 33, 17, 64, 4, 2, 0, 1, 5, 247, 0, 0
        ]
    );
    let packets: Vec<_> = replies
        .iter()
        .flat_map(|transfer| transfer.chunks_exact(4))
        .collect();
    assert!(packets.contains(&[9, 0x9a, 48, 127].as_slice()));
    assert!(packets.contains(&[8, 0x8a, 48, 0].as_slice()));
    Ok(())
}

#[test]
fn reboot_before_deferred_save_discards_pending_changes() -> Result<()> {
    let mut keyboard = boot()?;
    keyboard.advance_scans(370)?;
    let original = keyboard.display().clone();
    keyboard.perform(Gesture::Press {
        button: PanelButton::Program,
        milliseconds: 80,
    })?;
    assert_ne!(keyboard.display(), &original);
    assert!(keyboard.take_erased_pages().is_empty());
    keyboard.power_cycle()?;
    assert_eq!(keyboard.elapsed_ms(), 0);
    keyboard.advance_scans(370)?;
    assert_eq!(keyboard.display(), &original);
    Ok(())
}

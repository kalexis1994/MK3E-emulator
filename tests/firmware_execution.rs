//! Golden hashes come from the previous Python emulator, not the Rust implementation.
use anyhow::Result;
use keylab61_lab::{
    display::{PanelTransfer, Scene},
    emulation::{probe_unmodeled_hardware, render_scene, simulate_board},
    firmware::{ApplicationImage, DEFAULT_PACKAGE, routines::*},
};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

fn load_installed_firmware() -> Result<ApplicationImage> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PACKAGE));
    ApplicationImage::open(&path)
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn display_matches_the_original_emulator_byte_for_byte() -> Result<()> {
    let image = load_installed_firmware()?;
    let scene = Scene::parse(include_str!("../examples/velvet-keys.json"))?;
    let result = render_scene(&image, &scene)?;
    assert_eq!(result.trace.calls[DRAW_GLYPH.name], 53);
    assert_eq!(result.trace.transfers.len(), 24);
    assert_eq!(result.trace.delay_arguments, [5, 5]);
    assert_eq!(
        digest(result.frame.bytes()),
        "0ca63a3c792d30561afa5a5ae48e06ea11597419c351b37dc56ee92d3daa23f1"
    );
    assert_eq!(
        digest(result.startup.bytes()),
        "a6b0748d1480ae6745a905cdcc7669795aae3006186776389e6d1c3f64374309"
    );
    let bytes: Vec<u8> = result
        .trace
        .initialization
        .iter()
        .flat_map(|transfer| match transfer {
            PanelTransfer::Command(bytes) | PanelTransfer::Data(bytes) => bytes.iter().copied(),
        })
        .collect();
    assert_eq!(
        digest(&bytes),
        "f1cb22995a9aace38239e300ba433e6f46f25851b3667e0b4461e8cfdb13122c"
    );
    Ok(())
}

#[test]
fn board_reaches_the_original_scheduler() -> Result<()> {
    let board = simulate_board(&load_installed_firmware()?, 128)?;
    assert_eq!(board.stopped_at, REPEAT_SCHEDULER_PASS.address);
    assert_eq!(board.execution.synthetic_ticks, 128);
    assert_eq!(board.execution.register_accesses.len(), 158);
    assert_eq!(board.execution.initialization.len(), 58);
    assert!(board.ui_buffer_selected && board.initialization_matches);
    Ok(())
}

#[test]
fn bare_processor_reports_first_unmapped_register() -> Result<()> {
    let failure = probe_unmodeled_hardware(&load_installed_firmware()?)?;
    assert!(failure.contains("0800FE0A") && failure.contains("40022000"));
    Ok(())
}

#[test]
fn original_pixel_routine_sets_and_clears_bits_across_page_boundaries() -> Result<()> {
    let scene = Scene::parse(
        r#"{"layers":[
        {"draw":"clear","lit":true},
        {"draw":"clear","lit":false},
        {"draw":"pixel","x":0,"y":0,"lit":true},
        {"draw":"pixel","x":0,"y":7,"lit":true},
        {"draw":"pixel","x":0,"y":7,"lit":false},
        {"draw":"pixel","x":0,"y":8,"lit":true},
        {"draw":"pixel","x":59,"y":22,"lit":true},
        {"draw":"pixel","x":127,"y":63,"lit":true}
    ]}"#,
    )?;
    let result = render_scene(&load_installed_firmware()?, &scene)?;
    let mut expected = [0; 1024];
    expected[0] = 1;
    expected[128] = 1;
    expected[315] = 64;
    expected[1023] = 128;
    assert_eq!(result.frame.bytes(), expected);
    Ok(())
}

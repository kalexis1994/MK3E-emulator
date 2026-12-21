//! Reviewed SMALL MIDI lab profiles for the owner's 61-key instrument.
use super::*;
use crate::emulation::check_logo_member;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const DISPLAY_FINGERPRINT: &str =
    "efa5dfb77184e3820ed9f45a8bf2bebc3792ae0efdd689c9f52d9428cbbe7cb7";
// The new source layout shifts six Rust panic locations in the display-only guest.
// Seven bytes of line/column metadata changed. Exercise this rebuild offline only.
const DISPLAY_REPLAY_FINGERPRINT: &str =
    "f0f8daa59f3b42c6def86fb2063f8fab57b3cb01ce44e4fe4d7a06ed6ae9d09d";
const PANEL_FINGERPRINT: &str = "377296e97730b85df3485577d46c923470b083600a545c85c8b2481b9a490391";
// Only five Rust panic line numbers moved in the 0.0.10 offline rebuild.
const PANEL_REPLAY_FINGERPRINT: &str =
    "4b9d099fc579d17ad36634293e63fab93b5cdbb5700d126bac692c6688405b31";
const SURFACE_FINGERPRINT: &str =
    "426c5ad523893eadaaed234cce887fb430eba9ba4f0a2856c7daae465315bd2b";
// Four panic line numbers moved in small_panel.rs. Preserve the installed 0.0.11 package.
const SURFACE_REPLAY_FINGERPRINT: &str =
    "cc34a5781aec9f220b18bc0244999c98404797ef40810fbf55fe8ee544fc7353";
const PERFORMANCE_FINGERPRINT: &str =
    "494629a56610ae6dbac61d5f39a81f527727dec5bf2af56bbcb20d0f509f5a2e";
// Only the performance.rs panic line at offset 23740 changed (66 to 89).
const PERFORMANCE_REPLAY_FINGERPRINT: &str =
    "fa4199647a363216b15be3c2ade4c98582dbbc161f0ba524816f01ea494e917e";
const VELOCITY_FINGERPRINT: &str =
    "8655a951a15291eee05f801cdc3357393792fe1cf010f9a61f0b91a08c2cb962";
// Only the panic line numbers in performance.rs and capture.rs moved (offsets 24072, 24668).
const VELOCITY_REPLAY_FINGERPRINT: &str =
    "caf1199510e0c884392745cf9fa49cd2a87f526a0c32ddaadd582839be188e70";
const CONTROLS_FINGERPRINT: &str =
    "e155465bebd8654c99846d5db8de0baa47267625dd2496078b6b3923ee051a5c";
fn controls_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("controls")
}
fn velocity_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("velocity")
}
fn performance_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("performance")
}
fn surface_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("surface")
}
fn panel_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("panel")
}

pub(crate) struct DisplayPackage {
    archive: Vec<u8>,
    pub(crate) application: Vec<u8>,
}

impl DisplayPackage {
    pub(crate) fn save(self) -> Result<()> {
        ensure!(
            controls_profile()
                || (velocity_profile() && digest(&self.application) == VELOCITY_FINGERPRINT)
                || (performance_profile() && digest(&self.application) == PERFORMANCE_FINGERPRINT)
                || (surface_profile() && digest(&self.application) == SURFACE_FINGERPRINT)
                || (panel_profile() && digest(&self.application) == PANEL_FINGERPRINT)
                || digest(&self.application) == DISPLAY_FINGERPRINT,
            "Use the preserved package for historical SMALL profiles"
        );
        let output = Path::new(if controls_profile() {
            "out/small-controls-014"
        } else if velocity_profile() {
            "out/small-velocity-013"
        } else if performance_profile() {
            "out/small-performance-012"
        } else if surface_profile() {
            "out/small-surface-011"
        } else if panel_profile() {
            "out/small-panel-010"
        } else {
            "out/small-midi-009"
        });
        std::fs::create_dir_all(output)?;
        let path = output.join(if controls_profile() {
            "RackForge-61-CONTROLS-0.0.14.kle3"
        } else if velocity_profile() {
            "RackForge-61-VELOCITY-0.0.13.kle3"
        } else if performance_profile() {
            "RackForge-61-PERFORMANCE-0.0.12.kle3"
        } else if surface_profile() {
            "RackForge-61-SURFACE-0.0.11.kle3"
        } else if panel_profile() {
            "RackForge-61-PANEL-0.0.10.kle3"
        } else {
            "RackForge-61-SMALL-0.0.9.kle3"
        });
        let mut file = File::create_new(&path)?;
        file.write_all(&self.archive)?;
        file.sync_all()?;
        drop(file);
        ensure!(std::fs::read(&path)? == self.archive, "Readback differs");
        Ok(())
    }
}

pub(crate) fn small_midi_package() -> Result<DisplayPackage> {
    let (version, name, fingerprint) = if controls_profile() {
        (
            "0.0.14",
            "RackForge_61_CONTROLS__fw0_0_14_1__2026_12_21.bin",
            CONTROLS_FINGERPRINT,
        )
    } else if velocity_profile() {
        (
            "0.0.13",
            "RackForge_61_VELOCITY__fw0_0_13_1__2026_12_21.bin",
            VELOCITY_REPLAY_FINGERPRINT,
        )
    } else if performance_profile() {
        (
            "0.0.12",
            "RackForge_61_PERFORMANCE__fw0_0_12_1__2026_12_21.bin",
            PERFORMANCE_REPLAY_FINGERPRINT,
        )
    } else if surface_profile() {
        (
            "0.0.11",
            "RackForge_61_SURFACE__fw0_0_11_1__2026_12_21.bin",
            SURFACE_REPLAY_FINGERPRINT,
        )
    } else if panel_profile() {
        (
            "0.0.10",
            "RackForge_61_PANEL__fw0_0_10_1__2026_12_21.bin",
            PANEL_REPLAY_FINGERPRINT,
        )
    } else {
        (
            "0.0.9",
            "RackForge_61_SMALL__fw0_0_9_1__2026_12_21.bin",
            DISPLAY_REPLAY_FINGERPRINT,
        )
    };
    ensure!(
        cfg!(feature = "private-usb-test")
            && matches!(
                option_env!("RF_SMALL_MIDI"),
                Some("1" | "panel" | "surface" | "performance" | "velocity" | "controls")
            )
            && digest(NATIVE) == fingerprint
            && NATIVE.len().is_multiple_of(8),
        "Unexpected display build: {}",
        digest(NATIVE)
    );
    let mut header = [0u8; HEADER_SIZE];
    header[..6].copy_from_slice(&[0x75, 0x1c, 0x8c, 2, 0, 0]);
    header[6..10].copy_from_slice(&u32::try_from(NATIVE.len())?.to_le_bytes());
    header[11] = 1;
    header[12..16].copy_from_slice(&(APPLICATION_START as u32).to_le_bytes());
    header[16..20].copy_from_slice(&0x0803fff7u32.to_le_bytes());
    let sum = |bytes: &[u8]| bytes.iter().copied().fold(0u8, u8::wrapping_sub);
    header[10] = sum(NATIVE);
    header[63] = sum(&header[..63]);
    let manifest = json!({"version_number":version,"date":"2026_12_21","vendorid":"0x1C75",
        "method":"dfu","images":[{"image_num":0,"file_name":name,"productid":"652"}]});
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("info.json", options)?;
    writer.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    writer.start_file(name, options)?;
    writer.write_all(&header)?;
    writer.write_all(NATIVE)?;
    let archive = writer.finish()?.into_inner();
    let mut zip = zip::ZipArchive::new(Cursor::new(&archive))?;
    ensure!(
        zip.len() == 2
            && serde_json::from_reader::<_, Value>(zip.by_name("info.json")?)? == manifest,
        "Unexpected manifest"
    );
    let mut member = Vec::new();
    zip.by_name(name)?.read_to_end(&mut member)?;
    check_logo_member(&member)?;
    let application = member.split_off(HEADER_SIZE);
    ensure!(
        application == NATIVE && member == header,
        "Application readback mismatch"
    );
    drop(zip);
    Ok(DisplayPackage {
        archive,
        application,
    })
}

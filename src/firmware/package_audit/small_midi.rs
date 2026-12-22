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
    "54eed4e71614c2f50e99f3355d572d59e8ddb5b4e2d882a8c83876146725033a";
const SURFACE_FINGERPRINT: &str =
    "426c5ad523893eadaaed234cce887fb430eba9ba4f0a2856c7daae465315bd2b";
// Four panic line numbers moved in small_panel.rs. Preserve the installed 0.0.11 package.
const SURFACE_REPLAY_FINGERPRINT: &str =
    "b25a233acfe80c59bcc05b6d6ff36f3e8f73769bacbebf382cce908a9da2c139";
const PERFORMANCE_FINGERPRINT: &str =
    "494629a56610ae6dbac61d5f39a81f527727dec5bf2af56bbcb20d0f509f5a2e";
// Four panic line numbers moved (23044, 23740, 23932, 23948).
const PERFORMANCE_REPLAY_FINGERPRINT: &str =
    "453e0b54e1d5b2e77b8fc51904655f58fb02b643a8833edcd6623cf53eef34ce";
const VELOCITY_FINGERPRINT: &str =
    "8655a951a15291eee05f801cdc3357393792fe1cf010f9a61f0b91a08c2cb962";
// Five panic line numbers moved (24072, 24588, 24668, 26572, 26588).
const VELOCITY_REPLAY_FINGERPRINT: &str =
    "faa848f9c90dd70a711460832e124b7db0b46e61d0f5f29f953cfc48fed0641b";
const CONTROLS_FINGERPRINT: &str =
    "e155465bebd8654c99846d5db8de0baa47267625dd2496078b6b3923ee051a5c";
// Three panic locations moved in small_panel.rs and keybed.rs (25600, 27512, 27528).
const CONTROLS_REPLAY_FINGERPRINT: &str =
    "369bd47a9d10f2228a19c663e8a5cd54a13513c0209e374a387c0106d4fef022";
const REFRESH_FINGERPRINT: &str =
    "71ab22c15a728843dfbc8c3872ab14328079e69ac512f8cddcaae825ef9b9d03";
const STREAM_FINGERPRINT: &str = "fabefe339cbd034a2b660e4178b95ada035a4f19a200c836cedbaf342f777b87";
const DMA_FINGERPRINT: &str = "1d051f3846701b60c89db868161ca8af86388ebc6557f60bb0cfac41a405488b";
fn dma_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("dma")
}
fn stream_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("stream")
}
fn refresh_profile() -> bool {
    option_env!("RF_SMALL_MIDI") == Some("refresh")
}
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
            (dma_profile() && digest(&self.application) == DMA_FINGERPRINT)
                || (stream_profile() && digest(&self.application) == STREAM_FINGERPRINT)
                || (refresh_profile() && digest(&self.application) == REFRESH_FINGERPRINT)
                || (controls_profile() && digest(&self.application) == CONTROLS_FINGERPRINT)
                || (velocity_profile() && digest(&self.application) == VELOCITY_FINGERPRINT)
                || (performance_profile() && digest(&self.application) == PERFORMANCE_FINGERPRINT)
                || (surface_profile() && digest(&self.application) == SURFACE_FINGERPRINT)
                || (panel_profile() && digest(&self.application) == PANEL_FINGERPRINT)
                || digest(&self.application) == DISPLAY_FINGERPRINT,
            "Use the preserved package for historical SMALL profiles"
        );
        let output = Path::new(if dma_profile() {
            "out/small-dma-017"
        } else if stream_profile() {
            "out/small-stream-016"
        } else if refresh_profile() {
            "out/small-refresh-015"
        } else if controls_profile() {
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
        let path = output.join(if dma_profile() {
            "RackForge-61-DMA-0.0.17.kle3"
        } else if stream_profile() {
            "RackForge-61-STREAM-0.0.16.kle3"
        } else if refresh_profile() {
            "RackForge-61-REFRESH-0.0.15.kle3"
        } else if controls_profile() {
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
    let (version, name, fingerprint) = if dma_profile() {
        (
            "0.0.17",
            "RackForge_61_DMA__fw0_0_17_1__2026_12_21.bin",
            DMA_FINGERPRINT,
        )
    } else if stream_profile() {
        (
            "0.0.16",
            "RackForge_61_STREAM__fw0_0_16_1__2026_12_21.bin",
            STREAM_FINGERPRINT,
        )
    } else if refresh_profile() {
        (
            "0.0.15",
            "RackForge_61_REFRESH__fw0_0_15_1__2026_12_21.bin",
            REFRESH_FINGERPRINT,
        )
    } else if controls_profile() {
        (
            "0.0.14",
            "RackForge_61_CONTROLS__fw0_0_14_1__2026_12_21.bin",
            CONTROLS_REPLAY_FINGERPRINT,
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
                Some(
                    "1" | "panel"
                        | "surface"
                        | "performance"
                        | "velocity"
                        | "controls"
                        | "refresh"
                        | "stream"
                        | "dma"
                )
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

//! Reviewed payload identities. Historical emulation builds with shifted
//! panic metadata can be replayed but must never replace the installed image.
use crate::small_profile::SmallProfile;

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

pub(super) struct Release {
    pub version: String,
    pub member: String,
    pub folder: String,
    pub archive: String,
    pub installed_digest: &'static str,
    pub replay_digest: &'static str,
}

pub(super) fn release(profile: SmallProfile) -> Option<Release> {
    use SmallProfile::*;
    let (patch, label, installed_digest, replay_digest) = match profile {
        Disabled => return None,
        Display => (9, "SMALL", DISPLAY_FINGERPRINT, DISPLAY_REPLAY_FINGERPRINT),
        Panel => (10, "PANEL", PANEL_FINGERPRINT, PANEL_REPLAY_FINGERPRINT),
        Surface => (
            11,
            "SURFACE",
            SURFACE_FINGERPRINT,
            SURFACE_REPLAY_FINGERPRINT,
        ),
        Performance => (
            12,
            "PERFORMANCE",
            PERFORMANCE_FINGERPRINT,
            PERFORMANCE_REPLAY_FINGERPRINT,
        ),
        Velocity => (
            13,
            "VELOCITY",
            VELOCITY_FINGERPRINT,
            VELOCITY_REPLAY_FINGERPRINT,
        ),
        Controls => (
            14,
            "CONTROLS",
            CONTROLS_FINGERPRINT,
            CONTROLS_REPLAY_FINGERPRINT,
        ),
        Refresh => (15, "REFRESH", REFRESH_FINGERPRINT, REFRESH_FINGERPRINT),
        Stream => (16, "STREAM", STREAM_FINGERPRINT, STREAM_FINGERPRINT),
        Dma => (17, "DMA", DMA_FINGERPRINT, DMA_FINGERPRINT),
    };
    let version = format!("0.0.{patch}");
    let directory = if profile == Display {
        "midi".into()
    } else {
        label.to_ascii_lowercase()
    };
    Some(Release {
        member: format!("RackForge_61_{label}__fw0_0_{patch}_1__2026_12_21.bin"),
        folder: format!("out/small-{directory}-{patch:03}"),
        archive: format!("RackForge-61-{label}-{version}.kle3"),
        version,
        installed_digest,
        replay_digest,
    })
}

#[test]
fn release_names_and_export_boundaries_match_the_hardware_trials() {
    use SmallProfile::*;
    assert!(release(Disabled).is_none());
    for profile in [Display, Panel, Surface, Performance, Velocity, Controls] {
        let entry = release(profile).unwrap();
        assert_ne!(entry.replay_digest, entry.installed_digest);
    }
    for profile in [Refresh, Stream, Dma] {
        let entry = release(profile).unwrap();
        assert_eq!(entry.replay_digest, entry.installed_digest);
    }
    assert_eq!(release(Display).unwrap().folder, "out/small-midi-009");
    let current = release(Dma).unwrap();
    assert_eq!(current.folder, "out/small-dma-017");
    assert_eq!(
        current.member,
        "RackForge_61_DMA__fw0_0_17_1__2026_12_21.bin"
    );
    assert_eq!(current.archive, "RackForge-61-DMA-0.0.17.kle3");
}

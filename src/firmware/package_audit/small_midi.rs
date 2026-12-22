//! Reviewed SMALL MIDI lab profiles for the owner's 61-key instrument.
use super::*;
use crate::emulation::check_logo_member;
use std::io::{Cursor, Write};
#[path = "../../../firmware/src/package.rs"]
mod package;

mod releases;
use crate::small_profile::selected_profile;

fn current_release() -> Result<releases::Release> {
    releases::release(selected_profile()).context("Select a SMALL profile")
}

pub(crate) struct DisplayPackage {
    archive: Vec<u8>,
    pub(crate) application: Vec<u8>,
}

impl DisplayPackage {
    pub(crate) fn save(self) -> Result<()> {
        let release = current_release()?;
        ensure!(
            digest(&self.application) == release.installed_digest,
            "Use the preserved package for historical SMALL profiles"
        );
        let output = Path::new(&release.folder);
        std::fs::create_dir_all(output)?;
        let path = output.join(&release.archive);
        let mut file = File::create_new(&path)?;
        file.write_all(&self.archive)?;
        file.sync_all()?;
        drop(file);
        ensure!(std::fs::read(&path)? == self.archive, "Readback differs");
        Ok(())
    }
}

pub(crate) fn small_midi_package() -> Result<DisplayPackage> {
    let release = current_release()?;
    let version = &release.version;
    let name = release.member.as_str();
    ensure!(
        cfg!(feature = "private-usb-test")
            && digest(NATIVE) == release.replay_digest
            && NATIVE.len().is_multiple_of(8),
        "Unexpected display build: {}",
        digest(NATIVE)
    );
    let archive = package::encode(NATIVE, version, "2026_12_21", name)?;
    // Retain the independent emulator check on the actual ZIP member.
    let mut zip = zip::ZipArchive::new(Cursor::new(&archive))?;
    let mut member = Vec::new();
    zip.by_name(name)?.read_to_end(&mut member)?;
    check_logo_member(&member)?;
    let application = member.split_off(HEADER_SIZE);
    ensure!(application == NATIVE, "Application readback mismatch");
    drop(zip);
    Ok(DisplayPackage {
        archive,
        application,
    })
}

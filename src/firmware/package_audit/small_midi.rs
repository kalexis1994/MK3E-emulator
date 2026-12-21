//! One isolated display-only ARM build for the owner's 61-key instrument.
use super::*;
use crate::emulation::check_logo_member;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};

const NAME: &str = "RackForge_61_SMALL__fw0_0_9_1__2026_12_21.bin";
const FINGERPRINT: &str = "efa5dfb77184e3820ed9f45a8bf2bebc3792ae0efdd689c9f52d9428cbbe7cb7";

pub(crate) struct DisplayPackage {
    archive: Vec<u8>,
    pub(crate) application: Vec<u8>,
}

impl DisplayPackage {
    pub(crate) fn save(self) -> Result<()> {
        let output = Path::new("out/small-midi-009");
        std::fs::create_dir_all(output)?;
        let path = output.join("RackForge-61-SMALL-0.0.9.kle3");
        let mut file = File::create_new(&path)?;
        file.write_all(&self.archive)?;
        file.sync_all()?;
        drop(file);
        ensure!(std::fs::read(&path)? == self.archive, "Readback differs");
        Ok(())
    }
}

pub(crate) fn small_midi_package() -> Result<DisplayPackage> {
    ensure!(
        cfg!(feature = "private-usb-test")
            && option_env!("RF_SMALL_MIDI") == Some("1")
            && digest(NATIVE) == FINGERPRINT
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
    let manifest = json!({"version_number":"0.0.9","date":"2026_12_21","vendorid":"0x1C75",
        "method":"dfu","images":[{"image_num":0,"file_name":NAME,"productid":"652"}]});
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    writer.start_file("info.json", options)?;
    writer.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    writer.start_file(NAME, options)?;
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
    zip.by_name(NAME)?.read_to_end(&mut member)?;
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

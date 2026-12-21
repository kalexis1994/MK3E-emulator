//! Single fixed build 746 experiment. No external code inputs or device access.
use super::{APPLICATION_SIZE, ApplicationImage, HEADER_SIZE, archive, digest};
use crate::{
    display::Framebuffer,
    emulation::{check_logo_member, compare_display_usb, verify_rust_display},
    firmware::memory_layout::{APPLICATION_START, FLASH_PAGES},
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

const SOURCE: &str = "c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93";
const DISPLAY_DIGEST: &str = "7d017023adf023abdd620ebc421682482018337e55d06b3d7b8992398b816eef";
const DISPLAY_CALL: usize = (0x0800_96d8 - APPLICATION_START) as usize;
const PRESENT: &[u8; 4] = include_bytes!(concat!(env!("OUT_DIR"), "/startup_display_call.bin"));
pub(super) const DISPLAY_BYTES: &[u8] =
    include_bytes!(concat!(env!("OUT_DIR"), "/rust_display.bin"));
const NAME: &str = "RackForge-61-RUST-TICK-1.2.1-experimental.kle3";

fn display_member(original: &ApplicationImage, data: &mut Vec<u8>) -> Result<()> {
    ensure!(
        digest(DISPLAY_BYTES) == DISPLAY_DIGEST && *PRESENT == [0x2d, 0xf0, 0x34, 0xfa],
        "ARM display build differs from the reviewed executable"
    );
    ensure!(
        data[HEADER_SIZE..] == *original.bytes() && original.bytes().len() == APPLICATION_SIZE,
        "Unexpected application"
    );
    let call = HEADER_SIZE + DISPLAY_CALL;
    ensure!(
        data[call..call + 4] == [0xff, 0xf7, 0x6e, 0xff],
        "Unexpected startup presenter"
    );
    data[call..call + 4].copy_from_slice(PRESENT);
    data.extend_from_slice(DISPLAY_BYTES);
    let (header, body) = data.split_at_mut(HEADER_SIZE);
    let end = APPLICATION_START + body.len() as u64;
    ensure!(
        end <= FLASH_PAGES.end && end.is_multiple_of(8),
        "Invalid end of display image"
    );
    header[6..10].copy_from_slice(&u32::try_from(body.len())?.to_le_bytes());
    let checksum = |bytes: &[u8]| bytes.iter().copied().fold(0u8, u8::wrapping_sub);
    header[10] = checksum(body);
    header[63] = checksum(&header[..63]);
    check_logo_member(data)
}

fn prepare(path: &Path) -> Result<(Vec<u8>, Framebuffer, Value)> {
    let source = fs::read(path)?;
    ensure!(
        digest(&source) == SOURCE,
        "Expected stock KeyLab 1.2.1 build 746"
    );
    let original = ApplicationImage::open(path)?;
    let mut entries = archive::read(&source)?;
    ensure!(
        archive::encode_stored(&entries)? == source,
        "Lossy ZIP roundtrip"
    );
    let target = entries
        .iter_mut()
        .find(|e| e.name == original.member_name)
        .context("Missing 61 image")?;
    display_member(&original, &mut target.data)?;
    let bytes = archive::encode_stored(&entries)?;
    let rebuilt = archive::read(&bytes)?;
    for (expected, actual) in entries.iter().zip(&rebuilt) {
        ensure!(
            actual.name == expected.name && actual.data == expected.data,
            "ZIP content changed"
        );
    }
    let data = &archive::entry(&rebuilt, &original.member_name)?.data;
    check_logo_member(data)?;
    let candidate = ApplicationImage {
        member_name: original.member_name.clone(),
        payload: data[HEADER_SIZE..].to_vec(),
    };
    let (frame, display) = verify_rust_display(&original, &candidate)?;
    let usb = compare_display_usb(&original, &candidate)?;
    ensure!(
        usb["same_display_after_identity"] == true,
        "Display diverged after boot"
    );
    let report = json!({"experimental":true,"filename":NAME,"product":652,"version":"1.2.1",
        "source_sha256":SOURCE,"package_sha256":digest(&bytes),"member":candidate.member_name,
        "member_bytes":data.len(),"application_bytes":candidate.bytes().len(),
        "display_bytes":DISPLAY_BYTES.len(),"display_sha256":DISPLAY_DIGEST,
        "unused_bytes_before_next_page":FLASH_PAGES.end-APPLICATION_START-candidate.bytes().len() as u64,
        "openlab_checks":true,"display":display,"usb":usb,"physical_result":null});
    Ok((bytes, frame, report))
}

pub fn build_rust_splash(path: &Path, output: &Path) -> Result<(Framebuffer, Value)> {
    let (bytes, frame, report) = prepare(path)?;
    fs::create_dir_all(output)?;
    let target = output.join(NAME);
    let mut file = fs::File::create_new(&target)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    ensure!(
        fs::read(&target)? == bytes && digest(&fs::read(path)?) == SOURCE,
        "File check failed"
    );
    Ok((frame, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_vectors_and_logo_survive_the_rust_display_build() -> Result<()> {
        let path = Path::new(crate::firmware::DEFAULT_PACKAGE);
        let (bytes, _, report) = prepare(path)?;
        let original = ApplicationImage::open(path)?;
        let entries = archive::read(&bytes)?;
        let body = &archive::entry(&entries, &original.member_name)?.data[HEADER_SIZE..];
        assert_eq!(&body[..DISPLAY_CALL], &original.bytes()[..DISPLAY_CALL]);
        assert_eq!(
            &body[DISPLAY_CALL + 4..APPLICATION_SIZE],
            &original.bytes()[DISPLAY_CALL + 4..]
        );
        assert_eq!(&body[APPLICATION_SIZE..], DISPLAY_BYTES);
        assert_eq!(report["usb"]["both_match_normal_usb_reference"], true);
        let observed: Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/rust-splash.json"))?;
        let download = &observed["monitors"]["download"];
        assert_eq!(report["package_sha256"], download["archive_sha256"]);
        assert_eq!(report["member_bytes"], download["compared_bytes"]);
        Ok(())
    }
}

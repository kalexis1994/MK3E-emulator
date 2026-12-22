//! A fixed visual change on one known 61-key image. Never open a device.
use super::{ApplicationImage, HEADER_SIZE, archive, digest};
use crate::{
    display::{Framebuffer, WIDTH},
    emulation::compare_logo_images,
    firmware::memory_layout::*,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};

#[path = "../../../firmware/custom-firmware/src/font.rs"]
mod font;

const SOURCE: &str = "c57604bebb688f3c03d508ff5a24171fb142331edd64a1cdde815aad06dbfc93";
const LOGO: &str = "a6b0748d1480ae6745a905cdcc7669795aae3006186776389e6d1c3f64374309";
const TRIAL_PAYLOAD: &str = "5ba40287a7f3626f84c48685c3299eb3a8ca55ef12a484593ce2b3b8842ba340";
const FILENAME: &str = "RackForge-61-RF-TEST-SUM-1.2.1-experimental.kle3";
const OLD_TRIAL: &str = "f1acbafb68b04676435c04af6e49d46f6413d274bb413673eb7051ec287ec4c7";
const OFFSET: usize = (INITIAL_DATA_SOURCE - APPLICATION_START + STARTUP_BUFFER as u64
    - INITIALIZED_DATA.start) as usize;

// Use a literal label. A bitmap cannot report CPU state.
fn label() -> [u8; WIDTH] {
    let mut row = [0; WIDTH];
    row[..6].copy_from_slice(&[255, 255, 0, 126, 0, 60]);
    for (cell, letter) in row[12..54].chunks_exact_mut(6).zip(*b"RF TEST") {
        cell[..5].copy_from_slice(&font::columns(letter));
    }
    row[58..64].copy_from_slice(&[60, 0, 126, 0, 255, 90]);
    for i in 0..64 {
        row[64 + i] = !row[i];
    }
    row
}

/// Reproduce only the archived application for direct boot, without writing a package.
pub(crate) fn logo_control_image(original: &ApplicationImage) -> Result<ApplicationImage> {
    let mut trial = original.clone();
    ensure!(
        digest(&trial.payload[OFFSET..OFFSET + 1024]) == LOGO,
        "Unexpected startup logo"
    );
    trial.payload[OFFSET..OFFSET + WIDTH].copy_from_slice(&label());
    ensure!(
        digest(trial.bytes()) == TRIAL_PAYLOAD,
        "Different logo trial payload"
    );
    Ok(trial)
}

fn verify_difference(
    source: &[u8],
    candidate: &[u8],
    item: &archive::Entry,
    corrected: bool,
) -> Result<usize> {
    ensure!(source.len() == candidate.len(), "Archive size changed");
    let start = item.data_offset as usize + HEADER_SIZE + OFFSET;
    let local = item.local_header + 14;
    let central = item.directory_header + 16;
    let mut count = 0;
    for (index, (a, b)) in source.iter().zip(candidate).enumerate() {
        if a != b {
            ensure!(
                (start..start + WIDTH).contains(&index)
                    || (corrected
                        && [
                            item.data_offset as usize + 10,
                            item.data_offset as usize + 63
                        ]
                        .contains(&index))
                    || (local..local + 4).contains(&index)
                    || (central..central + 4).contains(&index),
                "Unexpected change outside logo and allowed checksums"
            );
            count += 1;
        }
    }
    ensure!(
        candidate[local..local + 4] == item.zip_crc32.to_le_bytes(),
        "Local CRC mismatch"
    );
    Ok(count)
}

// Scope the experiment to the already measured build 746 bitmap and its exact archive.
fn update_logo_sums(member: &mut [u8]) -> Result<()> {
    let (header, body) = member.split_at_mut(HEADER_SIZE);
    ensure!(
        digest(body) == TRIAL_PAYLOAD,
        "Unexpected display trial body"
    );
    let sum_byte = |data: &[u8]| data.iter().copied().fold(0u8, u8::wrapping_sub);
    header[10] = sum_byte(body);
    header[63] = sum_byte(&header[..63]);
    crate::emulation::check_logo_member(member)
}

fn prepare(path: &Path) -> Result<(Vec<u8>, Framebuffer, Value)> {
    let original = ApplicationImage::open(path)?;
    let source = fs::read(path)?;
    ensure!(
        digest(&source) == SOURCE,
        "Expected original 1.2.1 build 746 archive"
    );
    let mut entries = archive::read(&source)?;
    ensure!(
        archive::encode_stored(&entries)? == source,
        "Lossless ZIP round trip failed"
    );
    let member = entries
        .iter_mut()
        .find(|e| e.name == original.member_name)
        .context("61-key member missing")?;
    let payload = &mut member.data[HEADER_SIZE..];
    ensure!(
        payload == original.bytes(),
        "Expected build 746 startup image"
    );
    let control = logo_control_image(&original)?;
    payload.copy_from_slice(control.bytes());
    let archived = archive::encode_stored(&entries)?;
    ensure!(
        digest(&archived) == OLD_TRIAL,
        "Could not reproduce the original logo control"
    );
    let previous = archive::read(&archived)?;
    verify_difference(
        &source,
        &archived,
        archive::entry(&previous, &original.member_name)?,
        false,
    )?;
    let selected = entries
        .iter_mut()
        .find(|e| e.name == original.member_name)
        .context("Missing RF TEST member")?;
    update_logo_sums(&mut selected.data)?;
    let bytes = archive::encode_stored(&entries)?;
    let rebuilt = archive::read(&bytes)?;
    for (expected, actual) in entries.iter().zip(&rebuilt) {
        ensure!(
            expected.name == actual.name && expected.data == actual.data,
            "Member verification failed"
        );
    }
    let item = archive::entry(&rebuilt, &original.member_name)?;
    let differences = verify_difference(&source, &bytes, item, true)?;
    let old = archive::entry(&previous, &original.member_name)?;
    let changed_fields: Vec<_> = old
        .data
        .iter()
        .zip(&item.data)
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    ensure!(
        changed_fields == [10, 63],
        "Unexpected difference from the archived RF TEST member"
    );
    crate::emulation::check_logo_member(&item.data)?;
    let trial = ApplicationImage {
        member_name: original.member_name.clone(),
        payload: item.data[HEADER_SIZE..].to_vec(),
    };
    let (frame, replay) =
        compare_logo_images(&original, &trial, &trial.bytes()[OFFSET..OFFSET + 1024])?;
    let report = json!({
        "filename":FILENAME,"experimental":true,"source_sha256":SOURCE,
        "package_sha256":digest(&bytes),"bytes":bytes.len(),"changed_archive_bytes":differences,
        "model":"KeyLab Essential 61 mk3","product":652,"member":original.member_name,
        "payload_sha256":digest(trial.bytes()),"version_unchanged":"1.2.1",
        "previous_package_sha256":OLD_TRIAL,"member_changes_from_previous":changed_fields,
        "header_unchanged":false,"other_models_unchanged":true,"loader_acceptance":null,
        "openlab_file_checks_pass":true,
        "display_text":"RF TEST","replay":replay
    });
    Ok((bytes, frame, report))
}

pub fn build_logo_trial(path: &Path, output: &Path) -> Result<(Framebuffer, Value)> {
    let (bytes, frame, report) = prepare(path)?;
    fs::create_dir_all(output)?;
    let target = output.join(FILENAME);
    let mut file = fs::File::create_new(&target)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    ensure!(
        fs::read(target)? == bytes && digest(&fs::read(path)?) == SOURCE,
        "File verification failed"
    );
    Ok((frame, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_61_key_logo_and_checksums_change() -> Result<()> {
        let path = std::env::var_os("KEYLAB_FIRMWARE")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| crate::firmware::DEFAULT_PACKAGE.into());
        let (mut archive_bytes, _, report) = prepare(&path)?;
        assert_eq!(
            report["previous_package_sha256"],
            "f1acbafb68b04676435c04af6e49d46f6413d274bb413673eb7051ec287ec4c7"
        );
        assert_eq!(report["member_changes_from_previous"], json!([10, 63]));
        assert_eq!(report["openlab_file_checks_pass"], true);
        let physical: Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/corrected-logo.json"))?;
        assert_eq!(
            report["package_sha256"],
            physical["monitors"]["download"]["archive_sha256"]
        );
        assert_eq!(report["replay"]["changed_data_bytes"], 99);
        assert_eq!(report["replay"]["instruction_entries"], 321158);
        assert_eq!(report["replay"]["ram_overlay"], false);
        let entries = archive::read(&archive_bytes)?;
        let member = archive::entry(&entries, report["member"].as_str().unwrap())?;
        archive_bytes[member.data_offset as usize + HEADER_SIZE + OFFSET + WIDTH] ^= 1;
        assert!(verify_difference(&fs::read(path)?, &archive_bytes, member, true).is_err());
        let mut damaged = member.data.clone();
        damaged[HEADER_SIZE + OFFSET] ^= 1;
        assert!(crate::emulation::check_logo_member(&damaged).is_err());
        assert!(update_logo_sums(&mut damaged).is_err());
        Ok(())
    }
}

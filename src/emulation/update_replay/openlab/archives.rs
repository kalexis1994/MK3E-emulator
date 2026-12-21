//! Bind local evidence to the recorded archive before reading the selected product.
use super::member::Member;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Cursor, Read},
    path::Path,
};
use zip::ZipArchive;

#[derive(Deserialize)]
pub(super) struct Archive {
    pub archive_sha256: String,
    pub archive_name: String,
    pub members: Vec<Member>,
}

#[derive(Deserialize)]
struct Manifest {
    images: Vec<Image>,
}

#[derive(Deserialize)]
struct Image {
    productid: String,
    file_name: String,
}

impl Archive {
    pub fn keylab(&self) -> Result<&Member> {
        let mut matching = self.members.iter().filter(|m| m.product == 652);
        let selected = matching.next().context("Missing product 652")?;
        ensure!(matching.next().is_none(), "Ambiguous product 652");
        Ok(selected)
    }

    pub fn verify(&self, directory: &Path) -> Result<()> {
        let members = read_members(&directory.join(&self.archive_name), &self.archive_sha256)?;
        ensure!(
            members == self.members,
            "Member evidence mismatch for {}",
            self.archive_name
        );
        Ok(())
    }
}

pub(super) fn read_members(path: &Path, expected_hash: &str) -> Result<Vec<Member>> {
    let bytes = fs::read(path).with_context(|| format!("Reading {}", path.display()))?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == expected_hash,
        "Archive differs from recorded evidence for {}",
        path.display()
    );
    let mut zip = ZipArchive::new(Cursor::new(bytes))?;
    let manifest: Manifest = serde_json::from_reader(zip.by_name("info.json")?)?;
    manifest
        .images
        .into_iter()
        .map(|entry| {
            let mut bytes = Vec::new();
            zip.by_name(&entry.file_name)?.read_to_end(&mut bytes)?;
            let image = Member::read(&bytes)?;
            ensure!(
                image.product.to_string() == entry.productid,
                "Manifest product mismatch"
            );
            Ok(image)
        })
        .collect()
}

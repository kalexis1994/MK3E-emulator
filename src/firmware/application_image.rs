use super::{memory_layout::*, routines::RESET};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};
use zip::ZipArchive;

pub const DEFAULT_PACKAGE: &str = r"C:\ProgramData\Arturia\MIDI Control Center\Firmware\keylab-essential-61-mk3_Firmware_Update_1.2.1.kle3";
pub const APPLICATION_SHA256: &str =
    "c083043225fb6bd7fb4db5bf160b740bf8da7618781d892bbb41ecd41d4927f9";
pub(super) const HEADER_SIZE: usize = 64;
pub(super) const APPLICATION_SIZE: usize = 193_348;
pub(super) const USB_PRODUCT_ID: u16 = 0x028C;

#[derive(Deserialize)]
struct PackageManifest {
    version_number: String,
    images: Vec<ImageEntry>,
}

#[derive(Deserialize)]
struct ImageEntry {
    #[serde(rename = "productid")]
    product_id: String,
    file_name: String,
}

#[derive(Clone)]
pub struct ApplicationImage {
    pub member_name: String,
    pub(super) payload: Vec<u8>,
}

impl ApplicationImage {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
        let mut archive = ZipArchive::new(file)?;
        let manifest: PackageManifest =
            serde_json::from_reader(archive.by_name("info.json")?.take(65536))?;
        ensure!(
            manifest.version_number == "1.2.1",
            "Expected firmware version 1.2.1"
        );
        let mut candidates = manifest
            .images
            .into_iter()
            .filter(|entry| entry.product_id.parse() == Ok(USB_PRODUCT_ID));
        let selected = candidates.next().context("Missing 61-key image")?;
        ensure!(candidates.next().is_none(), "Ambiguous product id");
        let mut member = archive.by_name(&selected.file_name)?;
        ensure!(
            member.size() == (HEADER_SIZE + APPLICATION_SIZE) as u64,
            "Unexpected member size"
        );
        let mut header = [0; HEADER_SIZE];
        member.read_exact(&mut header)?;
        validate_header(&header)?;
        let mut payload = Vec::with_capacity(APPLICATION_SIZE);
        member
            .take(APPLICATION_SIZE as u64 + 1)
            .read_to_end(&mut payload)?;
        ensure!(
            format!("{:x}", Sha256::digest(&payload)) == APPLICATION_SHA256,
            "Address map requires build 746"
        );
        let image = Self {
            member_name: selected.file_name,
            payload,
        };
        ensure!(
            image.initial_stack() == SRAM.end && image.reset_vector() == RESET.address | 1,
            "Unexpected startup vectors"
        );
        Ok(image)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.payload
    }
    pub fn initial_stack(&self) -> u64 {
        self.word_at(APPLICATION_START)
    }
    pub fn reset_vector(&self) -> u64 {
        self.word_at(APPLICATION_START + 4)
    }

    pub(super) fn word_at(&self, address: u64) -> u64 {
        let offset = (address - APPLICATION_START) as usize;
        u32::from_le_bytes(
            self.payload[offset..offset + 4]
                .try_into()
                .expect("verified image word"),
        ) as u64
    }
}

fn validate_header(header: &[u8; HEADER_SIZE]) -> Result<()> {
    ensure!(
        header[0..2] == 0x1C75_u16.to_le_bytes(),
        "Unexpected vendor"
    );
    ensure!(
        header[2..4] == USB_PRODUCT_ID.to_le_bytes(),
        "Unexpected keyboard model"
    );
    ensure!(header[4..6] == [0, 0], "Unexpected image index");
    ensure!(
        header[6..10] == (APPLICATION_SIZE as u32).to_le_bytes(),
        "Incorrect payload size"
    );
    ensure!(
        header[12..16] == (APPLICATION_START as u32).to_le_bytes(),
        "Incorrect base address"
    );
    ensure!(
        header[16..20] == 0x0803_FFF7_u32.to_le_bytes(),
        "Incorrect slot limit"
    );
    Ok(())
}

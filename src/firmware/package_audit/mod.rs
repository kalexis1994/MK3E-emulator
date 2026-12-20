//! Read-only, build-specific packaging study. No device access or firmware output.
mod archive;
mod header;
pub(crate) mod startup;
#[cfg(test)]
mod tests;

use super::{
    ApplicationImage,
    application_image::{APPLICATION_SIZE, HEADER_SIZE, USB_PRODUCT_ID},
    memory_layout::{APPLICATION_START, FLASH_PAGES, USER_PROGRAM_STORAGE},
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

const GUEST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/custom-firmware.bin"));
const PRODUCTS: [u16; 3] = [0x024c, 0x028c, 0x02cc];
const MAX_PACKAGE: u64 = 1024 * 1024;

#[derive(Deserialize)]
struct Manifest {
    version_number: String,
    date: String,
    vendorid: String,
    method: String,
    images: Vec<Image>,
}

#[derive(Deserialize)]
struct Image {
    file_name: String,
    productid: String,
    image_num: u16,
}

fn hex(value: u64) -> String {
    format!("0x{value:08X}")
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn inspect(path: &Path, reference: &ApplicationImage) -> Result<Value> {
    let mut data = Vec::new();
    File::open(path)?
        .take(MAX_PACKAGE + 1)
        .read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= MAX_PACKAGE, "Unexpected package size");
    let entries = archive::read(&data)?;
    let manifest: Manifest = serde_json::from_slice(&archive::entry(&entries, "info.json")?.data)?;
    ensure!(
        manifest.version_number == "1.2.1"
            && manifest.vendorid == "0x1C75"
            && manifest.method == "dfu"
            && manifest.images.len() == 3,
        "Unexpected KeyLab manifest"
    );
    let mut products = BTreeSet::new();
    let mut members = Vec::new();
    let mut headers = Vec::new();
    for image in &manifest.images {
        let product = image
            .productid
            .parse::<u16>()
            .context("Expected decimal product id")?;
        ensure!(
            PRODUCTS.contains(&product) && products.insert(product),
            "Unexpected or duplicate product id"
        );
        let item = archive::entry(&entries, &image.file_name)?;
        let header = header::Header::parse(&item.data)?;
        ensure!(
            header.vendor == 0x1c75
                && header.product == product
                && header.index == image.image_num
                && image.image_num == 0,
            "Manifest/header mismatch for {}",
            item.name
        );
        ensure!(
            item.data[HEADER_SIZE..] == *reference.bytes(),
            "Application differs from the verified 61-key payload"
        );
        if product == USB_PRODUCT_ID {
            ensure!(
                image.file_name == reference.member_name,
                "Incorrect 61-key selection"
            );
        }
        let raw = &item.data[..HEADER_SIZE];
        headers.push(raw);
        members.push(json!({
            "file_name": image.file_name,
            "product_id": format!("0x{product:04X}"),
            "selected_61": product == USB_PRODUCT_ID,
            "image_number": image.image_num,
            "zip_data_offset": item.data_offset,
            "member_bytes": item.data.len(),
            "zip_crc32": hex(item.zip_crc32 as u64),
            "field_0a": format!("0x{:04X}", header.field_0a),
            "field_3f": format!("0x{:02X}", header.field_3f),
            "observed_header_sum_mod_256": raw.iter().fold(0u8, |sum, v| sum.wrapping_add(*v)),
            "base": hex(header.base as u64),
            "declared_limit": hex(header.limit as u64)
        }));
    }
    let varying: Vec<_> = (0..HEADER_SIZE)
        .filter(|&i| headers.iter().any(|bytes| bytes[i] != headers[0][i]))
        .collect();
    let comparison = archive::verify_round_trip(&data, &entries, reference.bytes())?;
    Ok(json!({
        "archive": {
            "bytes": data.len(),
            "sha256": digest(&data),
            "version": manifest.version_number,
            "date": manifest.date,
            "declared_method": manifest.method,
            "compression": "stored",
            "stock_round_trip": comparison,
        },
        "header_bytes": HEADER_SIZE,
        "varying_header_offsets": varying,
        "members": members,
        "shared_stock_application": {
            "sha256": digest(reference.bytes()),
            "startup": startup::compare(reference.bytes(), reference.bytes())?
        },
        "model": {
            "storage_start": hex(FLASH_PAGES.end),
            "user_programs_start": hex(USER_PROGRAM_STORAGE.start),
            "user_programs_end_exclusive": hex(USER_PROGRAM_STORAGE.end)
        },
        "custom_guest": {
            "target": "virtual-board-only",
            "sha256": digest(GUEST),
            "startup": startup::compare(GUEST, reference.bytes())?,
            "flash_ready": false,
            "blockers": [
                "The virtual linker supplies only the stack and reset vectors.",
                "The guest requires emulator SVC and virtual registers.",
                "Physical board, storage boundaries, bootloader acceptance and recovery remain unverified."
            ]
        }
    }))
}

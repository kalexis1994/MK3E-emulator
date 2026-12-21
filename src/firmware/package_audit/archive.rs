//! Reconstruct the stock file set in RAM and compare every uncompressed
//! member. The original package remains the only file read by this module.
use super::{APPLICATION_SIZE, HEADER_SIZE, header::Header};
use anyhow::{Context, Result, ensure};
use std::io::{Cursor, Read, Write};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(super) struct Entry {
    pub name: String,
    pub data: Vec<u8>,
    pub data_offset: u64,
    pub zip_crc32: u32,
    pub(super) local_header: usize,
    pub(super) directory_header: usize,
    options: SimpleFileOptions,
}

pub(super) fn read(source: &[u8]) -> Result<Vec<Entry>> {
    let mut archive = ZipArchive::new(Cursor::new(source))?;
    ensure!(archive.len() == 4, "Expected a manifest and three images");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        let name = file.name().to_owned();
        ensure!(
            file.compression() == CompressionMethod::Stored && !file.encrypted(),
            "Unexpected ZIP encoding for {name}"
        );
        let limit = if name == "info.json" {
            65536
        } else {
            // The RF RUST display build remains in build 746's final application page.
            HEADER_SIZE + APPLICATION_SIZE + super::rust_splash::DISPLAY_BYTES.len()
        };
        ensure!(
            file.size() <= limit as u64 && file.size() == file.compressed_size(),
            "Invalid size for {name}"
        );
        let mut data = Vec::new();
        (&mut file).take(limit as u64 + 1).read_to_end(&mut data)?;
        ensure!(
            data.len() as u64 == file.size(),
            "Read length mismatch for {name}"
        );
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(file.last_modified().context("Missing timestamp")?);
        entries.push(Entry {
            name,
            data,
            data_offset: file.data_start(),
            zip_crc32: file.crc32(),
            local_header: file.header_start().try_into()?,
            directory_header: file.central_header_start().try_into()?,
            options,
        });
    }
    Ok(entries)
}

pub(super) fn entry<'a>(entries: &'a [Entry], name: &str) -> Result<&'a Entry> {
    entries
        .iter()
        .find(|e| e.name == name)
        .with_context(|| format!("Missing archive entry {name}"))
}

#[derive(serde::Serialize)]
pub(super) struct Comparison {
    members_identical: bool,
    entire_zip_identical: bool,
    rebuilt_bytes: usize,
    default_writer_differences: usize,
    rebuilt_sha256: String,
}

pub(super) fn verify_round_trip(
    source: &[u8],
    entries: &[Entry],
    payload: &[u8],
) -> Result<Comparison> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for item in entries {
        writer.start_file(&item.name, item.options)?;
        if item.name == "info.json" {
            writer.write_all(&item.data)?;
        } else {
            let header = Header::parse(&item.data)?;
            writer.write_all(&header.encode())?;
            writer.write_all(payload)?;
        }
    }
    let mut bytes = writer.finish()?.into_inner();
    let default_writer_differences = source.iter().zip(&bytes).filter(|(a, b)| a != b).count()
        + source.len().abs_diff(bytes.len());
    let rebuilt = read(&bytes)?;
    for (original, copy) in entries.iter().zip(rebuilt) {
        // Reproduce the ZIP producer's version and attribute fields from the
        // observed build profile. Only use offsets from our own writer.
        apply_stock_zip_metadata(&mut bytes, &copy);
        ensure!(
            original.name == copy.name
                && original.data == copy.data
                && original.zip_crc32 == copy.zip_crc32,
            "Stock member round trip failed for {}",
            original.name
        );
    }
    Ok(Comparison {
        members_identical: true,
        entire_zip_identical: source == bytes,
        rebuilt_bytes: bytes.len(),
        default_writer_differences,
        rebuilt_sha256: super::digest(&bytes),
    })
}

// ZIP version 2.0, DOS creator, regular file mode 0666. These are ZIP
// metadata only. Member bytes, lengths, offsets and CRCs come from the writer.
fn apply_stock_zip_metadata(bytes: &mut [u8], entry: &Entry) {
    let local = entry.local_header;
    let directory = entry.directory_header;
    let version = 20u16.to_le_bytes();
    bytes[local + 4..local + 6].copy_from_slice(&version);
    bytes[directory + 4..directory + 6].copy_from_slice(&version);
    bytes[directory + 6..directory + 8].copy_from_slice(&version);
    bytes[directory + 38..directory + 42].copy_from_slice(&0x81B6_0000u32.to_le_bytes());
}

// Keep original ZIP metadata and let the ZIP writer calculate standard CRC32 fields.
pub(super) fn encode_stored(entries: &[Entry]) -> Result<Vec<u8>> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for entry in entries {
        writer.start_file(&entry.name, entry.options)?;
        writer.write_all(&entry.data)?;
    }
    let mut bytes = writer.finish()?.into_inner();
    for entry in read(&bytes)? {
        apply_stock_zip_metadata(&mut bytes, &entry);
    }
    Ok(bytes)
}

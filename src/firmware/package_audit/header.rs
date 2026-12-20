//! Layout observed in the three build 746 members. Retain opaque fields
//! literally when testing the stock representation.
use super::{APPLICATION_SIZE, APPLICATION_START, HEADER_SIZE};
use anyhow::{Result, ensure};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Header {
    pub vendor: u16,
    pub product: u16,
    pub index: u16,
    pub length: u32,
    pub field_0a: u16,
    pub base: u32,
    pub limit: u32,
    pub reserved: [u8; 43],
    pub field_3f: u8,
}

impl Header {
    pub fn parse(member: &[u8]) -> Result<Self> {
        ensure!(
            member.len() == HEADER_SIZE + APPLICATION_SIZE,
            "Unexpected build 746 member length"
        );
        let u16_at = |i| u16::from_le_bytes([member[i], member[i + 1]]);
        let u32_at =
            |i| u32::from_le_bytes([member[i], member[i + 1], member[i + 2], member[i + 3]]);
        let header = Self {
            vendor: u16_at(0),
            product: u16_at(2),
            index: u16_at(4),
            length: u32_at(6),
            field_0a: u16_at(10),
            base: u32_at(12),
            limit: u32_at(16),
            reserved: member[20..63].try_into()?,
            field_3f: member[63],
        };
        ensure!(
            header.length as usize == member.len() - HEADER_SIZE,
            "Incorrect payload length"
        );
        ensure!(
            header.base as u64 == APPLICATION_START && header.limit == 0x0803_FFF7,
            "Unexpected application bounds"
        );
        ensure!(header.reserved == [0; 43], "Unexpected bytes at 0x14..0x3E");
        Ok(header)
    }

    pub fn encode(&self) -> [u8; HEADER_SIZE] {
        let mut bytes = [0; HEADER_SIZE];
        bytes[..2].copy_from_slice(&self.vendor.to_le_bytes());
        bytes[2..4].copy_from_slice(&self.product.to_le_bytes());
        bytes[4..6].copy_from_slice(&self.index.to_le_bytes());
        bytes[6..10].copy_from_slice(&self.length.to_le_bytes());
        bytes[10..12].copy_from_slice(&self.field_0a.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.base.to_le_bytes());
        bytes[16..20].copy_from_slice(&self.limit.to_le_bytes());
        bytes[20..63].copy_from_slice(&self.reserved);
        bytes[63] = self.field_3f;
        bytes
    }
}

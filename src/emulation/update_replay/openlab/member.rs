//! File checks described by OpenLab's verify_image. This model never edits a member.
use anyhow::{Result, ensure};
use serde::Deserialize;

pub(super) const HEADER: usize = 64;

#[derive(Debug, Deserialize, PartialEq)]
pub(super) struct Member {
    pub product: u16,
    pub application_bytes: usize,
    application_base: String,
    vendor: u16,
    declared_bytes: u32,
    format_byte: u8,
    last_address: u32,
    reserved_zero: bool,
    initial_stack: u32,
    reset_vector: u32,
    header_sum_ok: bool,
    body_sum_ok: bool,
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, u8::wrapping_add)
}

impl Member {
    pub fn read(bytes: &[u8]) -> Result<Self> {
        ensure!(bytes.len() >= HEADER + 8, "Missing application vectors");
        let (header, body) = bytes.split_at(HEADER);
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        Ok(Self {
            product: u16::from_le_bytes([header[2], header[3]]),
            vendor: u16::from_le_bytes([header[0], header[1]]),
            application_bytes: body.len(),
            application_base: format!("{:#x}", word(12)),
            declared_bytes: word(6),
            format_byte: header[11],
            last_address: word(16),
            reserved_zero: header[20..63].iter().all(|&b| b == 0),
            initial_stack: word(HEADER),
            reset_vector: word(HEADER + 4),
            header_sum_ok: sum(header) == 0,
            body_sum_ok: sum(body).wrapping_add(header[10]) == 0,
        })
    }

    pub fn failures(&self) -> Result<Vec<&'static str>> {
        let base = u32::from_str_radix(self.application_base.trim_start_matches("0x"), 16)?;
        // Use wide arithmetic for the exclusive end even if the declared size is malformed.
        let end = u64::from(base) + u64::from(self.declared_bytes);
        let checks = [
            ("header_sum", self.header_sum_ok),
            ("vendor", self.vendor == 0x1c75),
            (
                "body_length",
                self.declared_bytes as usize == self.application_bytes,
            ),
            ("body_sum", self.body_sum_ok),
            ("format", self.format_byte == 1),
            ("address_limit", end <= u64::from(self.last_address) + 1),
            ("reserved", self.reserved_zero),
            (
                "stack",
                (0x2000_0000..=0x2004_0000).contains(&self.initial_stack),
            ),
            (
                "thumb_reset",
                self.reset_vector & 1 == 1
                    && self.reset_vector >= base
                    && u64::from(self.reset_vector) < end,
            ),
        ];
        Ok(checks
            .into_iter()
            .filter_map(|(name, ok)| (!ok).then_some(name))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_input_never_wraps_the_address_range() -> Result<()> {
        assert!(Member::read(&[0; HEADER + 7]).is_err());
        let mut member = Member::read(&[0; HEADER + 8])?;
        member.application_base = "0xfffffffc".into();
        member.last_address = u32::MAX;
        member.declared_bytes = 8;
        member.reset_vector = 0xfffffffd;
        let errors = member.failures()?;
        assert!(errors.contains(&"address_limit"));
        assert!(!errors.contains(&"thumb_reset"));
        assert!(errors.contains(&"stack"));
        Ok(())
    }

    #[test]
    fn body_and_header_changes_have_independent_effects() -> Result<()> {
        let mut bytes = [0; HEADER + 8];
        bytes[HEADER] = 1;
        let body = Member::read(&bytes)?.failures()?;
        assert!(body.contains(&"body_sum") && !body.contains(&"header_sum"));
        bytes[HEADER] = 0;
        bytes[20] = 1;
        let header = Member::read(&bytes)?.failures()?;
        assert!(header.contains(&"header_sum") && !header.contains(&"body_sum"));
        assert!(header.contains(&"reserved") && header.contains(&"body_length"));
        assert!(
            header.contains(&"format")
                && header.contains(&"vendor")
                && header.contains(&"thumb_reset")
        );
        Ok(())
    }
}

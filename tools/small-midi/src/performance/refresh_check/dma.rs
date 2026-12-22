//! Read cumulative counters outside the timed window. Never accept a
//! polling-only run as evidence of working DMA on 0.0.17.
use super::*;
use crate::refresh_protocol::DMA_TIMING;

#[derive(Debug, PartialEq)]
pub(super) struct Counters {
    decode_ticks: u32,
    spans: u32,
    bytes: u32,
    fallbacks: u32,
    errors: u32,
}

impl Counters {
    pub(super) fn read(device: &mut Device) -> Result<Self> {
        Self::parse(&device.exchange_raw(DMA_TIMING)?)
    }

    fn parse(reply: &[u8]) -> Result<Self> {
        ensure!(
            reply.len() == 26 && reply.starts_with(b"RF\x01\x20\x14\0"),
            "Invalid DMA report"
        );
        let field = |offset| u32::from_le_bytes(reply[offset..offset + 4].try_into().unwrap());
        Ok(Self {
            decode_ticks: field(6),
            spans: field(10),
            bytes: field(14),
            fallbacks: field(18),
            errors: field(22),
        })
    }

    pub(super) fn since(self, before: Self) -> Self {
        Self {
            decode_ticks: self.decode_ticks.wrapping_sub(before.decode_ticks),
            spans: self.spans.wrapping_sub(before.spans),
            bytes: self.bytes.wrapping_sub(before.bytes),
            fallbacks: self.fallbacks.wrapping_sub(before.fallbacks),
            errors: self.errors.wrapping_sub(before.errors),
        }
    }

    pub(super) fn report(&self, frames: u32) {
        println!(
            "Frame decode mean ticks={:.3} dma_spans={} dma_bytes={} fallbacks={} errors={}",
            self.decode_ticks as f64 / frames as f64,
            self.spans,
            self.bytes,
            self.fallbacks,
            self.errors
        );
    }

    pub(super) fn validate(&self, scene: Scene, frames: u32) -> Result<()> {
        ensure!(
            self.errors == 0 && self.fallbacks == 0,
            "LCD DMA failed or fell back to polling"
        );
        if matches!(scene, Scene::Full) {
            ensure!(
                self.spans == 8 * frames && self.bytes == 1024 * frames,
                "Incomplete full-frame DMA coverage"
            );
        }
        Ok(())
    }
}

#[test]
fn reject_incomplete_dma_or_polling_and_handle_counter_wrap() {
    let mut packet = b"RF\x01\x20\x14\0".to_vec();
    for n in [2u32, 8, 1024, 0, 0] {
        packet.extend(n.to_le_bytes());
    }
    assert!(Counters::parse(&packet[..25]).is_err());
    let mut sample = Counters::parse(&packet).unwrap();
    sample.validate(Scene::Full, 1).unwrap();
    assert!(sample.validate(Scene::Full, 2).is_err());
    sample.fallbacks = 1;
    assert!(sample.validate(Scene::Menu, 1).is_err());
    sample.fallbacks = 0;
    sample.errors = 1;
    assert!(sample.validate(Scene::Meters, 1).is_err());
    let prior = Counters {
        decode_ticks: u32::MAX,
        ..Counters::parse(&packet).unwrap()
    };
    assert_eq!(sample.since(prior).decode_ticks, 3);
    packet[3] = 30;
    assert!(Counters::parse(&packet).is_err());
}

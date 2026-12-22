//! Measure the same workload with no extra requests inside the timed loop.
use super::*;
use crate::refresh_protocol::FRAME_TIMING;

fn counters(reply: &[u8]) -> Result<[u32; 4]> {
    ensure!(
        reply.len() == 22 && reply.starts_with(b"RF\x01\x1e\x10\0"),
        "Invalid display timing"
    );
    Ok(std::array::from_fn(|i| {
        let start = 6 + 4 * i;
        u32::from_le_bytes(reply[start..start + 4].try_into().unwrap())
    }))
}

pub(super) struct Measurement {
    initial: Option<[u32; 4]>,
    dma: Option<dma::Counters>,
    display: Duration,
    controls: Duration,
    frames: u32,
}

impl Measurement {
    pub(super) fn start(device: &mut Device) -> Result<Self> {
        let initial = if device.stream {
            Some(counters(&device.exchange_raw(FRAME_TIMING)?)?)
        } else {
            None
        };
        Ok(Self {
            initial,
            dma: if device.dma {
                Some(dma::Counters::read(device)?)
            } else {
                None
            },
            display: Duration::ZERO,
            controls: Duration::ZERO,
            frames: 0,
        })
    }

    pub(super) fn observe(&mut self, begin: Instant, ack: Instant, finished: Instant) {
        self.display += ack.duration_since(begin);
        self.controls += finished.duration_since(ack);
        self.frames += 1;
    }

    pub(super) fn report(self, device: &mut Device, scene: Scene) -> Result<()> {
        let frames = f64::from(self.frames);
        println!(
            "Host means in ms: image_to_ack={:.3} controls={:.3}",
            self.display.as_secs_f64() * 1000.0 / frames,
            self.controls.as_secs_f64() * 1000.0 / frames
        );
        if let Some(start) = self.initial {
            let end = counters(&device.exchange_raw(FRAME_TIMING)?)?;
            let [count, receive, prepare, paint] =
                std::array::from_fn(|i| end[i].wrapping_sub(start[i]));
            ensure!(
                count == self.frames,
                "Measured {count} LCD writes for {} frames",
                self.frames
            );
            println!(
                "Device means in ticks: usb_out={:.3} after_out={:.3} lcd_with_scans={:.3}",
                receive as f64 / frames,
                prepare as f64 / frames,
                paint as f64 / frames
            );
        }
        if let Some(initial) = self.dma {
            let sample = dma::Counters::read(device)?.since(initial);
            sample.report(self.frames);
            sample.validate(scene, self.frames)?;
        }
        Ok(())
    }
}

#[test]
fn timing_response_has_four_complete_little_endian_counters() {
    let mut report = b"RF\x01\x1e\x10\0".to_vec();
    for n in [150u32, 2200, 89, u32::MAX] {
        report.extend(n.to_le_bytes());
    }
    assert_eq!(counters(&report).unwrap(), [150, 2200, 89, u32::MAX]);
    assert!(counters(&report[..21]).is_err());
    report[3] = 5;
    assert!(counters(&report).is_err());
}

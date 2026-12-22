//! Opt-in physical test. A passing display alone cannot hide a stalled scanner.
use super::*;
use crate::{
    control_protocol::{ANALOG, ROTARY},
    demo,
    lcd::Lcd,
    surface::LiveSurface,
};
use anyhow::Context;

mod playing;
mod stages;
const COUNT: usize = 150;
const PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 30);

#[derive(Clone, Copy, Debug)]
enum Scene {
    Menu,
    Meters,
    Full,
}

fn image(scene: Scene, step: usize) -> [u8; 1024] {
    match scene {
        Scene::Menu => {
            let mut lcd = Lcd::new();
            lcd.text(5, 0, b"RACKFORGE", 1);
            for (row, label) in ["SESSION", "MIXER", "MASTER FX", "PATTERNS", "CLIPS"]
                .iter()
                .enumerate()
            {
                lcd.text(5, row * 10 + 12, label.as_bytes(), 1);
            }
            lcd.invert(0, step % 5 * 10 + 11, 128, 9);
            lcd.bytes
        }
        Scene::Meters => demo::screen((step % 100) as u8),
        // Every byte changes, with no constant runs. Force raw fallback.
        Scene::Full => std::array::from_fn(|i| ((i * 73 + step) % 256) as u8),
    }
}

/// Match Desktop's changed-page mask before comparing the two protocols.
fn changed_pages(sequence: u32, previous: &[u8; 1024], next: &[u8; 1024]) -> Vec<u8> {
    let mut packet = present(sequence, *next);
    packet.truncate(23);
    packet[10] = 0;
    for (index, (before, after)) in previous
        .chunks_exact(128)
        .zip(next.chunks_exact(128))
        .enumerate()
    {
        if before != after {
            packet[10] |= 1 << index;
            packet.extend(after);
        }
    }
    let length = (packet.len() - 6) as u16;
    packet[4..6].copy_from_slice(&length.to_le_bytes());
    packet
}

fn present(sequence: u32, pixels: [u8; 1024]) -> Vec<u8> {
    let mut frame = b"RF\x01\x03\x11\x04".to_vec();
    frame.extend(sequence.to_le_bytes());
    frame.push(255);
    frame.extend([0; 12]);
    frame.extend(pixels);
    frame
}

pub(crate) fn run(device: &mut Device, command: &str) -> Result<()> {
    let live_scene = match command {
        "refresh-check" => None,
        "refresh-play" => Some(Scene::Meters),
        "refresh-full-play" => Some(Scene::Full),
        _ => anyhow::bail!("Unknown refresh workload"),
    };
    device.request(HELLO)?;
    ensure!(device.refresh, "Requires SMALL refresh 0.0.15");
    let result = measure(device, live_scene);
    let released = device.request(HELLO);
    result?;
    released?;
    Ok(())
}

fn measure(device: &mut Device, live_scene: Option<Scene>) -> Result<()> {
    device.request(&present(1, image(Scene::Menu, 0)))?;
    ensure!(
        arm(device, settings(std::iter::empty())?)? == 0,
        "ADC fault"
    );
    std::thread::sleep(Duration::from_millis(100));
    let mut passed = true;
    let playing = live_scene.is_some();
    let (scenes, count) = if let Some(scene) = live_scene.as_ref() {
        playing::wait_for_dial(device)?;
        println!("Measuring 900 {scene:?} frames");
        (std::slice::from_ref(scene), 900)
    } else {
        (&[Scene::Menu, Scene::Meters, Scene::Full][..], COUNT)
    };
    for &scene in scenes {
        let mut motion = playing::Activity::default();
        // Do not count the transition into a different workload.
        let mut previous = image(scene, 0);
        device.request(&present(device.sequence + 1, previous))?;
        let mut cycles = Vec::with_capacity(count);
        let mut intervals = Vec::with_capacity(count);
        let mut misses = 0;
        let mut lost = 0;
        let mut invalid = 0;
        let mut last_ack = None;
        let mut stages = stages::Measurement::start(device)?;
        let scans = timing::scan_count(device)?;
        let start = Instant::now();
        let mut scheduled = start;
        for step in 1..=count {
            std::thread::sleep(scheduled.saturating_duration_since(Instant::now()));
            let begin = Instant::now();
            let next = image(scene, step);
            let reply = device.request(&changed_pages(device.sequence + 1, &previous, &next))?;
            previous = next;
            let ack = Instant::now();
            if let Some(last) = last_ack.replace(ack) {
                intervals.push(ack.duration_since(last));
            }
            LiveSurface::check_switches(device)?;
            let batch = NoteBatch::drain(&device.exchange_raw(EVENTS)?)?;
            lost = batch.lost;
            let (_, analog) =
                controls::analog_sample(&device.exchange_raw(ANALOG)?)?.context("No ADC sample")?;
            invalid |= controls::rotary_sample(&device.exchange_raw(ROTARY)?)?
                .context("No encoder sample")?
                .invalid;
            if playing {
                motion.observe(&reply[10..], &batch, analog[0]);
            }
            let finished = Instant::now();
            cycles.push(finished.duration_since(begin));
            stages.observe(begin, ack, finished);
            scheduled += PERIOD;
            if finished > scheduled {
                misses += 1;
                // Never catch up by bursting through overdue frames.
                scheduled = finished;
            }
        }
        let completed = timing::scan_count(device)?
            .checked_sub(scans)
            .context("Scanner restarted")?;
        let scan_hz = f64::from(completed) / start.elapsed().as_secs_f64();
        let fps = intervals.len() as f64 / intervals.iter().sum::<Duration>().as_secs_f64();
        intervals.sort_unstable();
        cycles.sort_unstable();
        let ok = misses == 0
            && lost == 0
            && invalid == 0
            && intervals[count - 2] <= Duration::from_millis(50)
            && fps >= 29.9
            && (990.0..=1010.0).contains(&scan_hz);
        println!(
            "{scene:?} frames={count} fps={fps:.2} cycle_p95_us={} worst_us={} ack_gap_max_us={} missed_deadlines={misses} scans_per_s={scan_hz:.1} lost={lost} invalid_encoders={invalid:x} pass={ok}",
            cycles[(count * 95).div_ceil(100) - 1].as_micros(),
            cycles[count - 1].as_micros(),
            intervals.last().unwrap().as_micros()
        );
        stages.report(device)?;
        if playing {
            motion.report();
        }
        passed &= ok;
    }
    ensure!(
        passed,
        "30 FPS with uninterrupted scan not established for every scene"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        frame_patch::CommittedFrame,
        refresh_protocol::{FULL_WIDTH, expand},
        wire,
    };

    fn transfer_count(packet: &[u8]) -> usize {
        let mut sysex = [0; wire::MAX_SYSEX];
        let size = wire::encode(packet, &mut sysex).unwrap();
        size.div_ceil(3).div_ceil(16)
    }

    #[test]
    fn measure_usb_packets_and_replay_the_same_workloads_offline() {
        for scene in [Scene::Menu, Scene::Meters, Scene::Full] {
            let mut base = CommittedFrame::default();
            let mut previous = image(scene, 0);
            base.commit(&present(1, previous));
            let mut transfers = Vec::new();
            let mut legacy = Vec::new();
            for step in 1..=COUNT {
                let next = image(scene, step);
                let raw = changed_pages(step as u32 + 1, &previous, &next);
                assert_ne!(raw[10], 0);
                legacy.push(if raw[10].count_ones() > 4 {
                    let [head, tail] = crate::display_transfer::split(&raw).unwrap();
                    transfer_count(&head) + transfer_count(&tail)
                } else {
                    transfer_count(&raw)
                });
                let patch = base.encode(&raw);
                if let Some(patch) = &patch {
                    let mut spans = FULL_WIDTH;
                    let mut expanded = [0; 1047];
                    let n = expand(patch, &previous, &mut expanded, &mut spans).unwrap();
                    assert_eq!(&expanded[..n], raw);
                }
                transfers.push(transfer_count(patch.as_deref().unwrap_or(&raw)));
                base.commit(&raw);
                previous = next;
            }
            transfers.sort_unstable();
            legacy.sort_unstable();
            println!(
                "{scene:?} USB OUT packets previous_median={} median={} max={}",
                legacy[COUNT / 2],
                transfers[COUNT / 2],
                transfers[COUNT - 1]
            );
            match scene {
                Scene::Full => assert!(transfers.iter().all(|&n| n == 26)),
                Scene::Menu => assert!(transfers[COUNT - 1] <= 2),
                Scene::Meters => assert!(transfers[COUNT - 1] < 12),
            }
        }
    }
}

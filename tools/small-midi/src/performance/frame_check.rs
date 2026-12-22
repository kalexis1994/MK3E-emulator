//! Compare identical LCD workloads while the physical 1 kHz scanner is active.
use super::*;

fn present(device: &mut Device, step: u8, pages: usize) -> Result<()> {
    let screen = crate::demo::screen(step);
    for start in (0..8).step_by(pages) {
        let end = (start + pages).min(8);
        let mut packet = b"RF\x01\x03".to_vec();
        packet.extend(((17 + (end - start) * 128) as u16).to_le_bytes());
        packet.extend((device.sequence + 1).to_le_bytes());
        packet.push((((1u16 << (end - start)) - 1) << start) as u8);
        packet.extend([0; 12]);
        packet.extend(&screen[start * 128..end * 128]);
        device.request(&packet)?;
    }
    Ok(())
}

pub(crate) fn run(device: &mut Device) -> Result<()> {
    device.request(HELLO)?;
    ensure!(
        device.controls && !device.refresh,
        "Expected 0.0.14. Use refresh-check for 0.0.15"
    );
    present(device, 0, 8)?;
    let result = measure(device);
    let release = device.request(HELLO);
    result?;
    release?;
    Ok(())
}

fn measure(device: &mut Device) -> Result<()> {
    for (delay, pages) in [(3, 8), (3, 4), (3, 2), (6, 8), (12, 8)] {
        ensure!(
            arm(device, settings(std::iter::empty())?)? == 0,
            "ADC fault"
        );
        if !timing::set_delay(device, delay)? {
            let contacts = device.exchange_raw(CONTACTS)?;
            println!(
                "Pending {delay} us, contact_bits={}",
                contacts[10..34].iter().map(|v| v.count_ones()).sum::<u32>()
            );
            continue;
        }
        let mut previous = NoteBatch::drain(&device.exchange_raw(EVENTS)?)?.lost;
        let mut cycles = Vec::new();
        let mut times = Vec::new();
        let baseline = previous;
        let mut gaps = 0;
        for step in 1..=6 {
            let start = Instant::now();
            present(device, step, pages)?;
            times.push(start.elapsed().as_micros());
            let batch = NoteBatch::drain(&device.exchange_raw(EVENTS)?)?;
            gaps += usize::from(batch.lost != previous);
            previous = batch.lost;
            controls::analog_sample(&device.exchange_raw(crate::control_protocol::ANALOG)?)?;
            controls::rotary_sample(&device.exchange_raw(crate::control_protocol::ROTARY)?)?;
            device.exchange_raw(crate::panel_protocol::SNAPSHOT)?;
            cycles.push(start.elapsed().as_micros());
            std::thread::sleep(Duration::from_millis(75).saturating_sub(start.elapsed()));
        }
        times.sort_unstable();
        cycles.sort_unstable();
        println!(
            "delay={delay} pages={pages} frames=6 display_us={} max_us={} cycle_us={} frames_with_gaps={gaps} lost={}",
            times[3],
            times[5],
            cycles[3],
            previous.saturating_sub(baseline)
        );
    }
    Ok(())
}

//! Exercise the 0.0.11 commands via the compiled ARM guest and modeled pins.
use super::*;
use crate::emulation::Rgb;
#[path = "../../../../firmware/native-firmware/src/panel_protocol.rs"]
#[allow(dead_code)]
mod protocol;
use protocol::*;

fn ticks(cpu: &mut Cpu<'_>, n: usize) -> Result<()> {
    for _ in 0..n {
        interrupt::tick(cpu)?;
    }
    Ok(())
}
fn mask(reply: &[u8], field: usize) -> u32 {
    u32::from_le_bytes(reply[field..field + 4].try_into().unwrap())
}

pub(super) fn verify_surface(cpu: &mut Cpu<'_>) -> Result<()> {
    let reject = b"RF\x01\xff\0\0";
    assert_eq!(exchange(cpu, SNAPSHOT, false)?, reject);
    assert_eq!(
        exchange(cpu, HELLO, false)?,
        if performance::selected() {
            performance::capabilities()
        } else {
            CAPABILITIES
        }
    );
    exchange(cpu, b"RF\x01\x06\x05\0\x96\0\x02\0\x3f", false)?;
    // Physical row/column order, independently compared with the stock descriptors.
    for (index, id) in SWITCH_ROUTES.into_iter().enumerate() {
        if id == 255 {
            continue;
        }
        cpu.get_data_mut().matrix_columns[index / 6] = 1 << (index % 6);
        ticks(cpu, 2)?;
        let raw = exchange(cpu, SNAPSHOT, false)?;
        assert_eq!(
            (mask(&raw, 10), mask(&raw, 14), raw.len()),
            (1 << id, 0, 24)
        );
        ticks(cpu, 1)?;
        let press = exchange(cpu, SNAPSHOT, false)?;
        assert_eq!(mask(&press, 14), 1 << id);
        assert_eq!(&press[24..], &[id + 1]);
        cpu.get_data_mut().matrix_columns = [0; 5];
        ticks(cpu, 3)?;
        let release = exchange(cpu, SNAPSHOT, false)?;
        assert_eq!(mask(&release, 14), 0);
        assert_eq!(&release[24..], &[RELEASE | (id + 1)]);
    }
    cpu.get_data_mut().matrix_columns = [1, 1, 0, 0, 0];
    ticks(cpu, 152)?;
    let held = exchange(cpu, SNAPSHOT, false)?;
    assert_eq!(&held[24..], &[3, 17]);
    ticks(cpu, 1)?;
    let held = exchange(cpu, SNAPSHOT, false)?;
    assert_eq!(mask(&held, 18), (1 << 2) | (1 << 16));
    assert_eq!(&held[24..], &[HOLD | 3, HOLD | 17]);
    cpu.get_data_mut().matrix_columns = [0; 5];
    ticks(cpu, 3)?;
    assert_eq!(
        &exchange(cpu, SNAPSHOT, false)?[24..],
        &[RELEASE | 3, RELEASE | 17]
    );

    // Overrun is visible, and the authoritative snapshot remains usable.
    for n in 0..4 {
        cpu.get_data_mut().matrix_columns = if n % 2 == 0 { [63; 5] } else { [0; 5] };
        ticks(cpu, 3)?;
    }
    let report = exchange(cpu, SNAPSHOT, false)?;
    assert_eq!(report.len(), 36);
    assert_eq!(mask(&report, 14), 0);
    assert_eq!(&report[22..24], &[52, 0]);
    assert_eq!(&report[24..], &(1..=12u8).collect::<Vec<_>>());
    let next = exchange(cpu, SNAPSHOT, false)?;
    assert_eq!(&next[22..25], &[0, 0, 13]);
    exchange(cpu, HELLO, false)?;
    assert_eq!(exchange(cpu, SNAPSHOT, false)?.len(), 24);

    let mut frame = b"RF\x01\x0a\x6c\0".to_vec();
    let mut colors = [Rgb(0, 0, 0); 36];
    for (index, color) in colors.iter_mut().enumerate() {
        let r = index as u8 % 7;
        let g = index as u8 / 7;
        *color = Rgb(r, g, 5);
        frame.extend([r, g, 5]);
    }
    cpu.get_data_mut().bus.transfers.clear();
    assert_eq!(exchange(cpu, &frame, false)?, b"RF\x01\x0b\x04\0\x01\0\0\0");
    assert_eq!(cpu.get_data().led_colors, Some(colors));
    for page in 0..6 {
        let read = exchange(cpu, &page_request(page), false)?;
        assert_eq!(&read[6..12], &[page, 63, 1, 0, 0, 0]);
        let start = 6 + 18 * page as usize;
        assert_eq!(&read[12..], &frame[start..start + 18]);
    }
    assert!(cpu.get_data().bus.transfers.is_empty());
    frame[6..].fill(63);
    exchange(cpu, &frame, false)?;
    assert_eq!(cpu.get_data().led_colors, Some([Rgb(7, 7, 7); 36]));
    frame[6] = 64;
    assert_eq!(exchange(cpu, &frame, false)?, reject);
    assert_eq!(cpu.get_data().led_colors, Some([Rgb(0, 0, 0); 36]));
    exchange(cpu, HELLO, false)?;
    assert_eq!(exchange(cpu, &page_request(6), false)?, reject);
    exchange(cpu, HELLO, false)?;
    let mut full = vec![0; 1047];
    full[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
    full[11] = 45;
    exchange(cpu, &full, false)?;
    frame[6..].fill(255);
    frame[6..9].copy_from_slice(&[12, 8, 30]);
    frame[78..81].fill(0);
    exchange(cpu, &frame, false)?;
    let mut expected = [Rgb(0, 0, 0); 36];
    expected[0] = Rgb(12, 8, 30);
    assert_eq!(cpu.get_data().led_colors, Some(expected));
    frame[78..81].fill(255);
    exchange(cpu, &frame, false)?;
    expected[24] = Rgb(45, 0, 0);
    assert_eq!(cpu.get_data().led_colors, Some(expected));
    cpu.get_data_mut().matrix_columns[3] = 1;
    ticks(cpu, 4)?;
    cpu.get_data_mut().matrix_columns[3] = 0;
    ticks(cpu, 3)?;
    assert_eq!(&exchange(cpu, SNAPSHOT, false)?[24..], &[25, RELEASE | 25]);
    assert_eq!(&exchange(cpu, POLL, false)?[10..], &[1]);
    ticks(cpu, 2000)?;
    assert_eq!(cpu.get_data().led_colors, Some([Rgb(0, 0, 0); 36]));
    assert_eq!(cpu.get_data().scans, 0);
    enumerate(cpu)?;
    Ok(())
}

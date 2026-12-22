//! Preempt the real Thumb SPI loop with synthetic scan interrupts. The
//! interrupt schedule stresses the FIFO, not the board's physical timing.
use super::*;
use crate::small_profile::{SmallProfile, selected_profile};
use RegisterARM::{PC, PRIMASK};

fn during_redraw(cpu: &mut Cpu<'_>) -> Result<()> {
    cpu.get_data_mut().bus.polls = 0;
    let dma = selected_profile() == SmallProfile::Dma;
    cpu.get_data_mut().lcd_dma.delay_for_scans = dma;
    let mut active_preemptions = 0;
    let mut samples = 0;
    for _ in 0..5000 {
        let pc = cpu.reg_read(PC)?;
        cpu.emu_start(pc | 1, PARK, 0, 128)?;
        if let Some(error) = cpu.get_data_mut().error.take() {
            bail!("{error}");
        }
        if cpu.reg_read(PC)? == PARK {
            assert_eq!(samples, 24);
            cpu.get_data_mut().lcd_dma.delay_for_scans = false;
            if dma {
                assert_eq!(active_preemptions, 8);
            }
            cpu.reg_write(PC, WAKE)?;
            return interrupt::service(cpu);
        }
        // Place one of the three ticks per page inside the active DMA wait.
        let pixel_tick = dma && samples % 3 == 2;
        let ready = if pixel_tick {
            cpu.get_data().lcd_dma.remaining != 0 && cpu.get_data().bus.transfers.len() == samples
        } else {
            cpu.get_data().bus.transfers.len() > samples
        };
        if ready && cpu.reg_read(PRIMASK)? == 0 {
            active_preemptions += usize::from(pixel_tick);
            match samples {
                0 => music::contacts(cpu, 24, true, false)?,
                10 => music::contacts(cpu, 24, true, true)?,
                18 => music::contacts(cpu, 24, false, false)?,
                _ => {}
            }
            cpu.get_data_mut().adc.sliders[8] = 1000 + samples as u16;
            cpu.get_data_mut().auxiliary_phases[0] = [2, 0, 1, 3][samples % 4];
            interrupt::tick_without_service(cpu)?;
            samples += 1;
        }
    }
    bail!("LCD did not finish under scan load")
}

pub(super) fn verify(cpu: &mut Cpu<'_>) -> Result<()> {
    cpu.get_data_mut().auxiliary_phases = [3; 9];
    start(cpu)?;
    let mut frame = vec![0; 1047];
    frame[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
    exchange(cpu, &frame, false)?;
    cpu.get_data_mut().bus.transfers.clear();

    // Two repeats per page fit in two USB transfers. Preempt on the final one.
    let mut patch = frame[..23].to_vec();
    patch[3] = refresh_protocol::PATCH;
    patch[4..8].copy_from_slice(&[49, 0, 2, 0]);
    for page in 0..8 {
        patch.extend([255, 1 + page, 255, 9 + page]);
        frame[23 + 128 * page as usize..][..64].fill(1 + page);
        frame[87 + 128 * page as usize..][..64].fill(9 + page);
    }
    let mut first = true;
    let ack = exchange_with_service(cpu, &patch, false, |cpu| {
        if core::mem::take(&mut first) {
            interrupt::service(cpu)
        } else {
            during_redraw(cpu)
        }
    })?;
    assert_eq!(&ack[..10], b"RF\x01\x05\x04\0\x02\0\0\0");
    assert_eq!(
        decode_frame(&cpu.get_data().bus.transfers)?.bytes(),
        &frame[23..]
    );
    assert_eq!(
        drain(cpu)?,
        [[0x90, 60, 88, 13, 10, 0], [0x80, 60, 0, 4, 0, 0]]
    );
    let analog = exchange(cpu, control_protocol::ANALOG, false)?;
    assert_eq!(&analog[10..12], &1023u16.to_le_bytes());
    let rotary = exchange(cpu, control_protocol::ROTARY, false)?;
    assert_eq!(&rotary[10..12], &24i16.to_le_bytes());

    // Literals separated by unmodified columns, including the last column.
    cpu.get_data_mut().bus.transfers.clear();
    cpu.get_data_mut().bus.allow_column_spans = true;
    patch.truncate(23);
    patch[4..11].copy_from_slice(&[23, 0, 3, 0, 0, 0, 128]);
    patch.extend([123, 128, 0xaa, 1, 128, 0xbb]);
    assert_eq!(exchange(cpu, &patch, false)?, b"RF\x01\x05\x04\0\x03\0\0\0");
    assert_eq!(
        cpu.get_data().bus.transfers,
        [
            PanelTransfer::Command(vec![0xb7]),
            PanelTransfer::Command(vec![0x18, 0]),
            PanelTransfer::Data(vec![0xaa, 16, 16, 0xbb]),
        ]
    );
    cpu.get_data_mut().bus.allow_column_spans = false;
    cpu.get_data_mut().bus.transfers.clear();
    patch[6] = 4;
    let mut invert = patch[..23].to_vec();
    invert[4] = 20;
    invert.extend([refresh_protocol::INVERT_COLUMNS, 127, 0xf0]);
    assert_eq!(
        exchange(cpu, &invert, false)?,
        b"RF\x01\x05\x04\0\x04\0\0\0"
    );
    let mut expected = vec![8 ^ 0xf0; 64];
    expected.extend([16 ^ 0xf0; 64]);
    expected[124] = 0x5a;
    expected[127] = 0x4b;
    assert_eq!(
        cpu.get_data().bus.transfers[2],
        PanelTransfer::Data(expected)
    );
    cpu.get_data_mut().bus.transfers.clear();
    patch[6] = 5;
    patch[23] = 124; // Crosses the last column. Never present a partial patch.
    assert_eq!(exchange(cpu, &patch, false)?, b"RF\x01\xff\0\0");
    assert_eq!(cpu.get_data().bus.transfers.len(), 24); // waiting screen only
    cpu.get_data_mut().adc.sliders = [0; 11];
    if selected_profile() >= SmallProfile::Stream {
        verify_stream(cpu)?;
    }
    Ok(())
}

fn verify_stream(cpu: &mut Cpu<'_>) -> Result<()> {
    start(cpu)?;
    let mut frame = vec![0; 1047];
    frame[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
    for (index, pixel) in frame[23..].iter_mut().enumerate() {
        *pixel = index.wrapping_mul(73) as u8;
    }
    // A reset must invalidate queued data even when foreground never ran.
    let mut wire_bytes = [0; wire::MAX_SYSEX];
    let n = wire::encode(&frame, &mut wire_bytes).unwrap();
    let mut events = [0; 1616];
    let size = wire::usb_events(&wire_bytes[..n], &mut events).unwrap();
    assert_eq!(size.div_ceil(64), 26);
    for chunk in events[..128].chunks_exact(64) {
        assert!(usb::out(cpu, chunk)?);
        usb::dispatch(cpu)?;
    }
    enumerate(cpu)?;
    start(cpu)?;
    let before = exchange(cpu, refresh_protocol::FRAME_TIMING, false)?;
    let counter =
        |data: &[u8], offset| u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap());
    cpu.get_data_mut().bus.transfers.clear();
    let mut packets = 0;
    let ack = exchange_with_service(cpu, &frame, false, |cpu| {
        packets += 1;
        if packets == 26 {
            assert_eq!(cpu.get_data().ep1 & 0x3030, 0x2020);
            during_redraw(cpu)
        } else {
            assert!(cpu.get_data().bus.transfers.is_empty());
            assert_eq!(cpu.get_data().ep1 & 0x3030, 0x3020);
            if packets % 5 == 0 {
                interrupt::tick_without_service(cpu)?;
            }
            Ok(())
        }
    })?;
    assert_eq!(packets, 26);
    assert_eq!(&ack[..10], b"RF\x01\x05\x04\0\x01\0\0\0");
    assert_eq!(
        decode_frame(&cpu.get_data().bus.transfers)?.bytes(),
        &frame[23..]
    );
    let after = exchange(cpu, refresh_protocol::FRAME_TIMING, false)?;
    assert_eq!(&after[..6], b"RF\x01\x1e\x10\0");
    for (offset, expected) in [(6, 1), (10, 5), (14, 0), (18, 24)] {
        assert_eq!(
            counter(&after, offset).wrapping_sub(counter(&before, offset)),
            expected
        );
    }
    assert_eq!(
        drain(cpu)?,
        [[0x90, 60, 88, 13, 10, 0], [0x80, 60, 0, 4, 0, 0]]
    );
    cpu.get_data_mut().adc.sliders = [0; 11];
    // Exercise ring wrap and partial drains. A damaged final byte must not
    // commit the frame even though the endpoint already accepted its prefix.
    for sequence in 2..=4 {
        frame[6] = sequence;
        frame[23..].rotate_left(17);
        cpu.get_data_mut().bus.transfers.clear();
        let mut received = 0;
        let damaged = sequence == 4;
        let reply = exchange_with_service(cpu, &frame, damaged, |cpu| {
            received += 1;
            if received % 7 == 0 || received == 26 {
                interrupt::service(cpu)?;
            }
            Ok(())
        })?;
        assert_eq!(received, 26);
        if damaged {
            assert_eq!(reply, b"RF\x01\xff\0\0");
            assert_eq!(cpu.get_data().bus.transfers.len(), 24);
            assert_ne!(
                decode_frame(&cpu.get_data().bus.transfers)?.bytes(),
                &frame[23..]
            );
        } else {
            assert_eq!(&reply[..7], &[b'R', b'F', 1, 5, 4, 0, sequence]);
            assert_eq!(
                decode_frame(&cpu.get_data().bus.transfers)?.bytes(),
                &frame[23..]
            );
        }
    }
    assert_eq!(exchange(cpu, HELLO, false)?, capabilities());
    Ok(())
}

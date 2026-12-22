//! Count executed Thumb instructions, not cycles. Use the same raw payload,
//! scheduling and scanner state in both profiles. Physical time needs the board.
use super::*;
use crate::small_profile::{SmallProfile, selected_profile};
use std::{cell::Cell, rc::Rc};

fn details(cpu: &mut Cpu<'_>) -> Result<[u32; 5]> {
    let reply = exchange(cpu, b"RF\x01\x1f\0\0", false)?;
    ensure!(
        reply.len() == 26 && reply[..6] == *b"RF\x01\x20\x14\0",
        "Missing DMA report"
    );
    Ok(std::array::from_fn(|i| {
        u32::from_le_bytes(reply[6 + i * 4..10 + i * 4].try_into().unwrap())
    }))
}

pub(super) fn verify(cpu: &mut Cpu<'_>, stall: bool) -> Result<()> {
    performance::start(cpu)?;
    let dma = selected_profile() == SmallProfile::Dma;
    let before = if dma { details(cpu)? } else { [0; 5] };
    let mut frame = [0; 1047];
    frame[..11].copy_from_slice(b"RF\x01\x03\x11\x04\x01\0\0\0\xff");
    for (i, byte) in frame[23..].iter_mut().enumerate() {
        *byte = (i * 73 + 1) as u8;
    }
    cpu.get_data_mut().bus.transfers.clear();
    let counts = Rc::new(Cell::new([0u64; 3]));
    let totals = counts.clone();
    let hook = cpu.add_code_hook(1, 0, move |cpu, _, _| {
        let segment = match cpu.get_data().bus.transfers.len() {
            0 => 0,
            1..=23 => 1,
            _ => 2,
        };
        let mut values = totals.get();
        values[segment] += 1;
        totals.set(values);
    })?;
    // Earlier boots translated these blocks without the cost observer.
    cpu.ctl_flush_tb()?;
    let reply = exchange(cpu, &frame, false)?;
    cpu.remove_hook(hook)?;
    cpu.ctl_flush_tb()?;
    assert_eq!(reply, b"RF\x01\x05\x04\0\x01\0\0\0");
    assert_eq!(
        decode_frame(&cpu.get_data().bus.transfers)?.bytes(),
        &frame[23..]
    );
    let [input, paint, ack] = counts.get();
    ensure!(input > 0 && paint > 0 && ack > 0, "Missing execution trace");
    println!(
        "Raw redraw Thumb instructions: input_through_first_command={input} remaining_lcd={paint} ack={ack} total={}",
        input + paint + ack
    );
    if !dma {
        return Ok(());
    }
    // Regression budget for this fixed synthetic exchange, independent of frame rate.
    ensure!(
        input + paint + ack < 60_000 && paint < 7_000,
        "Raw redraw instruction regression"
    );
    let after = details(cpu)?;
    let delta: [u32; 5] = std::array::from_fn(|i| after[i].wrapping_sub(before[i]));
    assert_eq!(delta, [0, 8, 1024, 0, 0]);
    verify_recovery(cpu, frame, stall, after)
}

fn verify_recovery(
    cpu: &mut Cpu<'_>,
    mut frame: [u8; 1047],
    stall: bool,
    before: [u32; 5],
) -> Result<()> {
    let engine = &mut cpu.get_data_mut().lcd_dma;
    engine.stall = stall;
    engine.error = !stall;
    frame[6] = 2;
    frame[23..].rotate_left(7);
    cpu.get_data_mut().bus.transfers.clear();
    assert_eq!(exchange(cpu, &frame, false)?, b"RF\x01\xff\0\0");
    check_configuration(cpu)?;
    for control in [0x4002_0008, 0x4002_001c] {
        assert_eq!(word(cpu, control)? & 1, 0);
    }
    assert_eq!(word(cpu, 0x4002_0000)? & 0xff, 0);
    assert_eq!(word(cpu, 0x4002_080c)?, 32);
    // A new session must work with the bad DMA engine still present.
    performance::start(cpu)?;
    cpu.get_data_mut().bus.transfers.clear();
    frame[6] = 1;
    assert_eq!(exchange(cpu, &frame, false)?, b"RF\x01\x05\x04\0\x01\0\0\0");
    assert_eq!(
        decode_frame(&cpu.get_data().bus.transfers)?.bytes(),
        &frame[23..]
    );
    let after = details(cpu)?;
    assert_eq!(after[1..3], before[1..3]);
    assert_eq!(after[3..], [before[3] + 8, before[4] + 1]);
    exchange(cpu, HELLO, false)?;
    Ok(())
}

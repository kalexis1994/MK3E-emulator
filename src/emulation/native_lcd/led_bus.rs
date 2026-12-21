//! Check the peripheral configuration and reconstruct colors from DMA data.
use super::*;
use crate::emulation::Rgb;
const TIM: u64 = 0x4000_0400;
const DMA: u64 = 0x4002_0044;
const ISR: u64 = 0x4002_0000;
pub(super) const ORDER: [usize; 36] = [
    6, 7, 11, 9, 10, 8, 27, 26, 25, 24, 23, 22, 21, 20, 16, 17, 18, 19, 15, 14, 13, 12, 31, 30, 29,
    28, 0, 1, 2, 3, 4, 5, 32, 33, 34, 35,
];

pub(super) fn access(
    cpu: &mut Cpu<'_>,
    address: u64,
    width: usize,
    value: u32,
    idle_slots: usize,
) -> Result<()> {
    ensure!(width == 4, "Invalid DMA or timer access");
    if address == ISR + 4 {
        cpu.mem_write(ISR, &(word(cpu, ISR)? & !value).to_le_bytes())?;
    }
    if address != TIM || value & 1 == 0 {
        return Ok(());
    }
    ensure!(
        word(cpu, RCC + 0x38)? & 1 == 1
            && word(cpu, RCC + 0x3c)? & 2 == 2
            && word(cpu, RCC)? & 0x3800 == 0
            && word(cpu, RCC + 8)? & 0x7f3f == 0,
        "LED clocks invalid"
    );
    ensure!(
        word(cpu, 0x5000_0800)? & 0x3000 == 0x2000 && word(cpu, 0x5000_0820)? >> 24 & 15 == 1,
        "Expected PC6 AF1"
    );
    ensure!(
        word(cpu, TIM + 0x18)? == 0x68
            && word(cpu, TIM + 0x28)? == 0
            && word(cpu, TIM + 0x2c)? == 19
            && word(cpu, TIM + 0x20)? & 1 != 0
            && word(cpu, TIM + 12)? == 0x200,
        "Bad TIM3 pulse train"
    );
    ensure!(
        word(cpu, DMA)? == 0x591
            && word(cpu, DMA + 4)? as usize == 1034 + idle_slots
            && word(cpu, DMA + 8)? as u64 == TIM + 0x34
            && word(cpu, 0x4002_080c)? == 32,
        "Bad DMA4 request"
    );
    let source = u64::from(word(cpu, DMA + 12)?);
    ensure!(
        source >= SRAM.start + 4
            && source + 2068 + 2 * idle_slots as u64 <= SRAM.end
            && source & 1 == 0,
        "Bad LED buffer"
    );
    let bytes = cpu.mem_read_as_vec(source, 2068 + 2 * idle_slots)?;
    ensure!(
        bytes[2068..].iter().all(|&v| v == 0),
        "LED idle tail is not low"
    );
    let decoded = decode(&bytes[..2068])?;
    if cpu.get_data().fault != Fault::LedDma {
        cpu.get_data_mut().led_colors = Some(decoded);
        cpu.get_data_mut().led_frames += 1;
        // Instant completion is simulated. No timer edges occur on a real pin.
        cpu.mem_write(DMA + 4, &[0; 4])?;
        cpu.mem_write(ISR, &0x2000u32.to_le_bytes())?;
    }
    Ok(())
}

fn decode(data: &[u8]) -> Result<[Rgb; 36]> {
    ensure!(
        data.len() == 2068 && data[..2] == [5, 0] && data[2..340].iter().all(|&b| b == 0),
        "Invalid LED prefix"
    );
    let mut colors = [Rgb::default(); 36];
    for (group, id) in data[340..].chunks_exact(48).zip(ORDER) {
        let mut grb = [0; 3];
        for (i, pulse) in group.as_chunks::<2>().0.iter().enumerate() {
            let ticks = u16::from_le_bytes(*pulse);
            ensure!(matches!(ticks, 5 | 10), "Bad LED duty cycle");
            grb[i / 8] = (grb[i / 8] << 1) | u8::from(ticks == 10);
        }
        colors[id] = Rgb(grb[1], grb[0], grb[2]);
    }
    Ok(colors)
}

#[test]
fn malformed_prefix_or_pulse_is_rejected() {
    let mut data = [0u8; 2068];
    data[0] = 5;
    data[340..].chunks_exact_mut(2).for_each(|p| p[0] = 5);
    assert!(decode(&data).is_ok());
    data[338] = 5;
    assert!(decode(&data).is_err());
    data[338] = 0;
    data[2066] = 9;
    assert!(decode(&data).is_err());
}

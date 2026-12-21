//! Drive the real ARM scanner through synthetic GPIO and ADC samples.
use super::{control_protocol::*, *};

fn values(page: &[u8], count: usize) -> Vec<u16> {
    page[10..10 + 2 * count]
        .chunks_exact(2)
        .map(|p| u16::from_le_bytes([p[0], p[1]]))
        .collect()
}

pub(super) fn verify(cpu: &mut Cpu<'_>) -> Result<()> {
    exchange(cpu, HELLO, false)?;
    assert_eq!(exchange(cpu, ANALOG, false)?, b"RF\x01\xff\0\0");
    cpu.get_data_mut().auxiliary_phases = [3; 9];
    cpu.get_data_mut().adc.sliders = [9, 8, 7, 6, 5, 4, 3, 2, 1, 2048, 4095];
    cpu.get_data_mut().adc.extra = [4095, 4094, 987];
    start(cpu)?;
    for pedal in [4095, 0, 100, 1900, 3000, 4095, 0] {
        cpu.get_data_mut().adc.extra[0] = pedal;
        ticks(cpu, 1)?;
        let page = exchange(cpu, ANALOG, false)?;
        assert_eq!(&page[..6], b"RF\x01\x19\x1e\0");
        assert_eq!(&page[34..], &[0, 1]);
        assert_eq!(
            values(&page, 12),
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 2048, 987, pedal]
        );
        assert_eq!(cpu.get_data().bus.pins & 1024, 0);
    }
    for (pitch, modulation) in [(0, 4095), (4095, 0), (2048, 2048)] {
        cpu.get_data_mut().adc.sliders[9] = pitch;
        cpu.get_data_mut().adc.extra[2] = modulation;
        ticks(cpu, 1)?;
        assert_eq!(
            &values(&exchange(cpu, ANALOG, false)?, 12)[9..],
            &[pitch, modulation, 0]
        );
    }
    assert!(drain(cpu)?.is_empty());
    for knob in 0..9 {
        for (phases, count) in [([2, 0, 1, 3], 4), ([1, 0, 2, 3], 0)] {
            for phase in phases {
                cpu.get_data_mut().auxiliary_phases[knob] = phase;
                ticks(cpu, 1)?;
            }
            let page = exchange(cpu, ROTARY, false)?;
            assert_eq!(&page[..6], b"RF\x01\x1b\x1e\0");
            let mut expected = [0; 9];
            expected[knob] = count;
            assert_eq!(values(&page, 9), expected);
            assert_eq!(&page[28..30], &[0, 0]);
            assert_eq!(&page[34..], &[0, 1]);
        }
    }
    cpu.get_data_mut().auxiliary_phases = [0; 9];
    ticks(cpu, 1)?;
    let diagonal = exchange(cpu, ROTARY, false)?;
    assert_eq!(values(&diagonal, 9), [0; 9]);
    assert_eq!(&diagonal[28..30], &511u16.to_le_bytes());
    start(cpu)?;
    assert_eq!(&exchange(cpu, ROTARY, false)?[28..30], &[0, 0]);
    cpu.get_data_mut().adc.stalled = true;
    ticks(cpu, 1)?;
    assert_eq!(exchange(cpu, ANALOG, false)?[34], 2);
    assert_eq!(cpu.get_data().bus.pins & 1024, 0);
    cpu.get_data_mut().adc.stalled = false;
    cpu.get_data_mut().adc.sliders = [0; 11];
    cpu.get_data_mut().adc.extra = [0; 3];
    start(cpu)?;
    assert_eq!(exchange(cpu, ANALOG, false)?[34], 0);
    Ok(())
}

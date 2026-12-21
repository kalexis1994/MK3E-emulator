//! Minimal single sequence ADC model. Conversion time and electrical levels are synthetic.
use super::*;

#[derive(Default)]
pub(in crate::emulation::native_lcd) struct Adc {
    pub(super) channels: [u16; 8],
    pub(super) stalled: bool,
    pub(super) sliders: [u16; 11],
    pub(super) extra: [u16; 3],
    bank: bool,
    next: Option<usize>,
    enabled: bool,
    calibrated: bool,
    configured: bool,
}
const BASE: u64 = 0x4001_2400;

pub(super) fn install(cpu: &mut Cpu<'_>) -> Result<()> {
    cpu.mem_map(BASE & !4095, 4096, Prot::READ | Prot::WRITE)?;
    cpu.add_mem_hook(
        HookType::MEM_READ | HookType::MEM_WRITE,
        BASE,
        BASE + 0x40,
        |cpu, kind, addr, width, value| {
            if let Err(error) = access(cpu, kind, addr, width, value as u32) {
                cpu.get_data_mut().error = Some(error.to_string());
                let _ = cpu.emu_stop();
            }
            true
        },
    )?;
    Ok(())
}

fn access(cpu: &mut Cpu<'_>, kind: MemType, addr: u64, width: usize, value: u32) -> Result<()> {
    ensure!(
        width == 4
            && word(cpu, RCC_APB)? & (1 << 20) != 0
            && word(cpu, RCC_RESET)? & (1 << 20) == 0,
        "ADC clock/reset"
    );
    let high = cpu.get_data().bus.pins & 1024 != 0;
    let extended = controls_profile();
    ensure!(
        word(cpu, 0x5000_0000)? & 0xffff == 0xffff
            && word(cpu, GPIO)? & (3 << 20) == 1 << 20
            && if extended {
                word(cpu, GPIO)? & 63 == 63
            } else {
                !high
            },
        "Pad bank not selected"
    );
    let adc = &mut cpu.get_data_mut().adc;
    let offset = addr - BASE;
    if kind == MemType::WRITE {
        match (offset, value) {
            (0x10, 0x40000000) => {
                adc.enabled = false;
                adc.configured = false;
                adc.calibrated = false;
                adc.next = None;
            }
            (8, 0x10000000) | (0, _) | (0x0c, 0x4000) | (0x14, 4) => {}
            (8, 0x90000000) => adc.calibrated = true,
            (0x28, mask) if adc.calibrated && mask == if extended { 2047 } else { 255 } => {
                adc.configured = true
            }
            (8, 0x10000001) if adc.configured => adc.enabled = true,
            (8, 0x10000005) if adc.enabled && adc.next.is_none() => {
                adc.next = Some(0);
                adc.bank = high;
            }
            _ => bail!("Unexpected ADC write {offset:x} {value:x}"),
        }
        return Ok(());
    }
    let result = match offset {
        8 => 0x10000000 | u32::from(adc.enabled) | (u32::from(adc.next.is_some()) << 2),
        0 => {
            u32::from(adc.enabled)
                | (u32::from(adc.configured) << 13)
                | (u32::from(adc.next.is_some() && !adc.stalled) << 2)
        }
        0x40 => {
            let channel = adc.next.context("Unexpected ADC read")?;
            ensure!(adc.bank == high, "Bank switched during conversion");
            adc.next = (channel < if extended { 10 } else { 7 }).then_some(channel + 1);
            u32::from(if high {
                adc.sliders[channel]
            } else if channel >= 8 {
                adc.extra[channel - 8]
            } else {
                adc.channels[channel]
            })
        }
        _ => bail!("Unexpected ADC read"),
    };
    cpu.mem_write(addr, &result.to_le_bytes())?;
    Ok(())
}

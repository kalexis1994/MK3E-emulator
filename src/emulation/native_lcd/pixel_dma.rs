//! Model only the two SPI1 byte channels. Delay completion by status reads,
//! including one poll with TX complete and RX still active. No wall clock.
use super::*;

const ISR: u64 = 0x4002_0000;
const RX: u64 = ISR + 8;
const TX: u64 = ISR + 0x1c;
const MUX: u64 = 0x4002_0800;
const CR2: u64 = SPI + 4;

#[derive(Default)]
pub(super) struct Engine {
    pub(super) remaining: u8,
    pub(super) delay_for_scans: bool,
    pub(super) spans: usize,
    pub(super) bytes: usize,
    pub(super) stall: bool,
    pub(super) error: bool,
}

pub(super) fn access(
    cpu: &mut Cpu<'_>,
    kind: MemType,
    address: u64,
    width: usize,
    value: u32,
) -> Result<bool> {
    if kind == MemType::READ {
        if address == ISR && cpu.get_data().lcd_dma.remaining != 0 {
            advance(cpu)?;
        }
        return Ok(false);
    }
    match address {
        CR2 if value == 0x1701 => {
            check_configuration(cpu)?;
            ensure!(
                word(cpu, RX)? == 0x2001 && word(cpu, TX)? == 0x1090,
                "RX must be armed first"
            );
        }
        CR2 if value == 0x1703 => {
            validate(cpu)?;
            let engine = &mut cpu.get_data_mut().lcd_dma;
            engine.remaining = if engine.delay_for_scans { 64 } else { 3 };
        }
        CR2 if value == 0x1700 => {
            let dma = &mut cpu.get_data_mut().lcd_dma;
            ensure!(
                dma.remaining == 0 || dma.error || dma.stall,
                "Aborted active display DMA"
            );
            dma.remaining = 0;
        }
        CR2 => bail!("Unexpected SPI1 request configuration"),
        0x4002_0800 | 0x4002_0804 => {
            ensure!(
                width == 4 && value == 16 + ((address - MUX) / 4) as u32,
                "Wrong SPI1 request"
            );
            return Ok(true);
        }
        0x4002_0004 if value & 0xff != 0 => {
            ensure!(value == 0xff, "Display cleared unrelated DMA flags")
        }
        _ => {}
    }
    Ok(false)
}

fn validate(cpu: &Cpu<'_>) -> Result<()> {
    ensure!(
        word(cpu, RCC + 0x38)? & 1 == 1
            && word(cpu, CR2)? == 0x1701
            && word(cpu, SPI)? == 0x347
            && !cpu.get_data().receive,
        "SPI1 unavailable"
    );
    ensure!(
        word(cpu, MUX)? == 16 && word(cpu, MUX + 4)? == 17 && word(cpu, MUX + 12)? == 32,
        "Incorrect DMA routing"
    );
    ensure!(
        word(cpu, RX)? == 0x2001
            && word(cpu, TX)? == 0x1091
            && word(cpu, RX + 8)? as u64 == DATA
            && word(cpu, TX + 8)? as u64 == DATA,
        "Incorrect display channels"
    );
    let size = u64::from(word(cpu, TX + 4)?);
    let source = u64::from(word(cpu, TX + 12)?);
    let sink = u64::from(word(cpu, RX + 12)?);
    ensure!(
        (32..=128).contains(&size)
            && u64::from(word(cpu, RX + 4)?) == size
            && source >= SRAM.start
            && source + size <= SRAM.end
            && SRAM.contains(&sink)
            && !(source..source + size).contains(&sink),
        "Invalid display DMA memory range"
    );
    ensure!(
        word(cpu, ISR)? & 0xff == 0 && cpu.get_data().lcd_dma.remaining == 0,
        "Stale completion"
    );
    ensure!(
        cpu.get_data().bus.pins & (CS | DC | RESET) == DC | RESET,
        "Unselected LCD data"
    );
    Ok(())
}

fn advance(cpu: &mut Cpu<'_>) -> Result<()> {
    let flags = word(cpu, ISR)?;
    if cpu.get_data().lcd_dma.stall {
        return Ok(());
    }
    if cpu.get_data().lcd_dma.error {
        cpu.mem_write(ISR, &(flags | 0x80).to_le_bytes())?;
        return Ok(());
    }
    cpu.get_data_mut().lcd_dma.remaining -= 1;
    match cpu.get_data().lcd_dma.remaining {
        1 => {
            cpu.mem_write(TX + 4, &[0; 4])?;
            cpu.mem_write(ISR, &(flags | 0x20).to_le_bytes())?;
        }
        0 => {
            let count = word(cpu, RX + 4)? as usize;
            let source = word(cpu, TX + 12)? as u64;
            let sink = word(cpu, RX + 12)? as u64;
            let data = cpu.mem_read_as_vec(source, count)?;
            cpu.mem_write(sink, &[0xa5])?;
            let state = cpu.get_data_mut();
            for byte in data {
                state.bus.write(DATA, 1, u32::from(byte))?;
                state.bus.status()?;
            }
            state.lcd_dma.spans += 1;
            state.lcd_dma.bytes += count;
            cpu.mem_write(RX + 4, &[0; 4])?;
            cpu.mem_write(ISR, &(flags | 2).to_le_bytes())?;
        }
        _ => {}
    }
    Ok(())
}

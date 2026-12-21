//! Single-priority Cortex-M thread/MSP exception model. Events arrive at
//! instruction boundaries. The lab supplies stacking and handles EXC_RETURN.
use super::*;
use RegisterARM::*;

const ISER: u64 = 0xe000_e100;
const PENDING: u64 = 0xe000_e200;
const SYSTICK: u64 = 0xe000_e010;
const ICSR: u64 = 0xe000_ed04;
const ICER: u64 = ISER + 0x80;
const ICPR: u64 = PENDING + 0x80;
const SLEEP_CONTROL: u64 = 0xe000_ed10;
const SHPR3: u64 = 0xe000_ed20;
const IPR2: u64 = 0xe000_e408;
const EXC_RETURN: u64 = 0xffff_fff9;
const STACKED: [RegisterARM; 8] = [R0, R1, R2, R3, R12, LR, PC, XPSR];
const SAVED: [RegisterARM; 8] = [R4, R5, R6, R7, R8, R9, R10, R11];

pub(super) fn install(cpu: &mut Cpu<'static>, warm: bool) -> Result<()> {
    // Synthetic warm entry. A loader may have left timers or IRQs active.
    cpu.mem_write(SYSTICK, &7u32.to_le_bytes())?;
    cpu.mem_write(ISER, &0x4000_8100u32.to_le_bytes())?;
    cpu.mem_write(PENDING, &0x4000_8100u32.to_le_bytes())?;
    cpu.mem_write(ICSR, &0x1400_0000u32.to_le_bytes())?;
    // Opposite inherited priority orders. Preserve the neighboring priority fields.
    let (usb, tick) = if warm { (0xc0u32, 0u32) } else { (0, 0xc0) };
    cpu.mem_write(IPR2, &(0x4080_c000 | usb).to_le_bytes())?;
    cpu.mem_write(SHPR3, &(0x0080_0000 | tick << 24).to_le_bytes())?;
    cpu.mem_write(SLEEP_CONTROL, &0x16u32.to_le_bytes())?;
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        SYSTICK,
        ICSR,
        |cpu, _, addr, width, value| {
            let result = (|| -> Result<()> {
                match addr {
                    SYSTICK if value & 3 != 0 => check_policy(cpu)?,
                    IPR2 | SHPR3 | SLEEP_CONTROL => ensure!(
                        width == 4
                            && cpu.reg_read(PRIMASK)? == 1
                            && word(cpu, SYSTICK)? == 0
                            && word(cpu, ISER)? == 0,
                        "Exception policy changed with interrupts live"
                    ),
                    ICER | ICPR => {
                        ensure!(
                            width == 4 && cpu.reg_read(PRIMASK)? == 1 && word(cpu, SYSTICK)? == 0,
                            "Interrupt cleanup requires masked interrupts and stopped SysTick"
                        );
                        let target = addr - 0x80;
                        let remaining = word(cpu, target)? & !(value as u32);
                        cpu.mem_write(target, &remaining.to_le_bytes())?;
                    }
                    ISER => {
                        check_policy(cpu)?;
                        ensure!(
                            word(cpu, ISER)? == 0 && word(cpu, PENDING)? == 0,
                            "Uncleared IRQ before USB enable"
                        );
                    }
                    _ => {}
                }
                Ok(())
            })();
            if let Err(error) = result {
                cpu.get_data_mut().error = Some(error.to_string());
                let _ = cpu.emu_stop();
            }
            true
        },
    )?;
    cpu.add_intr_hook(|cpu, code| {
        cpu.get_data_mut().exception = Some(code);
        let _ = cpu.emu_stop();
    })?;
    Ok(())
}

fn check_policy(cpu: &Cpu<'_>) -> Result<()> {
    ensure!(
        word(cpu, SLEEP_CONTROL)? & 0x16 == 0,
        "Inherited core sleep policy"
    );
    ensure!(
        word(cpu, IPR2)? == 0x4080_c000 && word(cpu, SHPR3)? == 0x0080_0000,
        "USB and SysTick priority mismatch or adjacent field overwritten"
    );
    Ok(())
}

pub(super) fn check_entry(cpu: &Cpu<'_>) -> Result<()> {
    check_policy(cpu)?;
    // The system control page stores the last ICSR command, not a live core status.
    let enabled = if cpu.get_data().usb_timeout_expected {
        0
    } else {
        1 << 8
    };
    ensure!(
        word(cpu, ICSR)? == (1 << 25) | (1 << 27)
            && word(cpu, PENDING)? == 0
            && word(cpu, ISER)? == enabled,
        "Unexpected interrupt state at first sleep"
    );
    Ok(())
}

fn registers(cpu: &Cpu<'_>, list: [RegisterARM; 8]) -> Result<[u32; 8]> {
    let mut values = [0; 8];
    for (slot, reg) in values.iter_mut().zip(list) {
        *slot = cpu.reg_read(reg)? as u32;
    }
    Ok(values)
}

pub(super) fn usb(cpu: &mut Cpu<'_>) -> Result<bool> {
    let status = word(cpu, 0x4000_5c44)?;
    if status & word(cpu, 0x4000_5c40)? & 0x8400 != 0 {
        cpu.mem_write(PENDING, &(word(cpu, PENDING)? | 256).to_le_bytes())?;
    }
    let pending = word(cpu, PENDING)?;
    if pending & word(cpu, ISER)? & 256 == 0 || cpu.reg_read(PRIMASK)? != 0 {
        return Ok(false);
    }
    cpu.mem_write(PENDING, &(pending & !256).to_le_bytes())?;
    enter(cpu, 24)?;
    cpu.get_data_mut().irqs += 1;
    Ok(true)
}

pub(super) fn tick_without_service(cpu: &mut Cpu<'_>) -> Result<()> {
    ensure!(
        word(cpu, 0xe000_e010)? == 7 && word(cpu, 0xe000_e014)? == 15999,
        "SysTick disabled"
    );
    enter(cpu, 15)
}

pub(super) fn tick(cpu: &mut Cpu<'_>) -> Result<()> {
    tick_without_service(cpu)?;
    if cpu.reg_read(PC)? == WAKE {
        service(cpu)
    } else {
        resume(cpu)
    }
}

fn enter(cpu: &mut Cpu<'_>, slot: u32) -> Result<()> {
    ensure!(
        cpu.reg_read(PRIMASK)? == 0 && cpu.reg_read(IPSR)? == 0 && cpu.reg_read(CONTROL)? == 0,
        "Expected enabled thread on MSP"
    );
    let vector = u64::from(word(cpu, VECTOR_TABLE_REGISTER)?) + 4 * u64::from(slot);
    let entry = u64::from(word(cpu, vector)?);
    ensure!(
        entry & 1 == 1
            && (APPLICATION_START..APPLICATION_START + IMAGE.len() as u64).contains(&entry),
        "Invalid vector {slot}"
    );
    let sp = cpu.reg_read(MSP)?;
    ensure!(
        (SRAM.start + 256..=SRAM.end).contains(&sp) && sp & 3 == 0,
        "Bad stack"
    );
    let base = (sp - 32) & !7;
    let saved = registers(cpu, SAVED)?;
    let mut frame = registers(cpu, STACKED)?;
    if frame[6] == PARK as u32 {
        frame[6] = WAKE as u32;
    }
    frame[7] |= 1 << 24;
    if sp & 4 != 0 {
        frame[7] |= 1 << 9;
    }
    for (i, value) in frame.iter().enumerate() {
        cpu.mem_write(base + 4 * i as u64, &value.to_le_bytes())?;
    }
    cpu.reg_write(MSP, base)?;
    cpu.reg_write(LR, EXC_RETURN)?;
    cpu.reg_write(XPSR, 0x0100_0000 | u64::from(slot))?;
    ensure!(cpu.reg_read(IPSR)? == u64::from(slot), "IPSR setup failed");
    cpu.get_data_mut().exception = None;
    let run = cpu.emu_start(entry, 0, 0, 8192);
    if let Some(e) = cpu.get_data_mut().error.take() {
        bail!("{e}")
    }
    let exception = cpu.get_data_mut().exception.take();
    let pc = cpu.reg_read(PC)?;
    ensure!(
        exception == Some(8) && pc == EXC_RETURN & !1,
        "Invalid exception return {slot}: {exception:?}, PC={pc:#x}, {run:?}"
    );
    run?;
    ensure!(
        cpu.reg_read(MSP)? == base && registers(cpu, SAVED)? == saved,
        "Handler corrupted stack or registers"
    );
    for (i, reg) in STACKED.into_iter().enumerate() {
        let value = word(cpu, base + 4 * i as u64)?;
        ensure!(value == frame[i], "Exception frame damaged");
        cpu.reg_write(
            reg,
            u64::from(if reg == XPSR {
                value & !(1 << 9)
            } else {
                value
            }),
        )?;
    }
    cpu.reg_write(MSP, sp)?;
    ensure!(cpu.reg_read(IPSR)? == 0, "Exception return failed");
    Ok(())
}

pub(super) fn service(cpu: &mut Cpu<'_>) -> Result<()> {
    let pc = cpu.reg_read(PC)?;
    ensure!(pc == WAKE, "Thread did not resume at WFE exit: {pc:#x}");
    cpu.get_data_mut().bus.polls = 0;
    resume(cpu)
}

pub(super) fn resume(cpu: &mut Cpu<'_>) -> Result<()> {
    let pc = cpu.reg_read(PC)?;
    cpu.emu_start(pc | 1, PARK, 0, 750_000)?;
    if let Some(e) = cpu.get_data_mut().error.take() {
        bail!("{e}")
    }
    ensure!(
        cpu.reg_read(PC)? == PARK && cpu.reg_read(PRIMASK)? == 0,
        "Foreground failed to sleep"
    );
    // An ISR during LCD work signals another pass. Model the latched event
    // consumed by WFE after the interrupted foreground has returned.
    if pc != WAKE {
        cpu.reg_write(PC, WAKE)?;
        return service(cpu);
    }
    Ok(())
}

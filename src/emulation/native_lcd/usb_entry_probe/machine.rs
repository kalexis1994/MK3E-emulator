//! Minimal mapped surface for the polling entry marker.
use super::*;

fn access_register(
    cpu: &mut Cpu<'_>,
    kind: MemType,
    address: u64,
    width: usize,
    value: u32,
) -> Result<()> {
    ensure!(width == 4, "Unexpected access width at {address:#x}");
    match address {
        RCC | 0x4002_102c | 0x4002_103c | 0x4002_1058 => access(cpu, kind, address, width, value),
        0xe000_e010 if kind == MemType::WRITE && value == 0 => Ok(()),
        _ => bail!("Unexpected entry register {address:#x}"),
    }
}

pub(super) fn boot(
    reset: u64,
    control: u64,
    mask: u64,
    warm: bool,
    timeout: bool,
) -> Result<Cpu<'static>> {
    let state = State {
        polling_entry: true,
        fault: if timeout {
            Fault::UsbClock
        } else {
            Fault::None
        },
        waits: ClockWaits {
            hsi48: 5,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, state)?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    let base = FLASH_PAGES.start;
    cpu.mem_map(
        base,
        (APPLICATION_START - base + PROBE.len() as u64).next_multiple_of(4096),
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, PROBE)?;
    let rw = Prot::READ | Prot::WRITE;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, rw)?;
    let fill = if warm { 0xa5 } else { 0x5a };
    cpu.mem_write(SRAM.start, &vec![fill; (SRAM.end - SRAM.start) as usize])?;
    usb::install(&mut cpu)?;
    for page in [0xe000_e000, RCC] {
        cpu.mem_map(page, 4096, rw)?;
        cpu.add_mem_hook(
            HookType::MEM_READ | HookType::MEM_WRITE,
            page,
            page + 4095,
            |cpu, kind, address, width, value| {
                if let Err(error) = access_register(cpu, kind, address, width, value as u32) {
                    cpu.get_data_mut().error = Some(error.to_string());
                    let _ = cpu.emu_stop();
                }
                true
            },
        )?;
    }
    if warm {
        usb::seed_handoff(&mut cpu)?;
        cpu.mem_write(RCC + 0x58, &0x2000u32.to_le_bytes())?;
    }
    cpu.reg_write(RegisterARM::MSP, SRAM.end - 256)?;
    cpu.reg_write(RegisterARM::PSP, SRAM.end - 512)?;
    cpu.reg_write(RegisterARM::CONTROL, control)?;
    cpu.reg_write(RegisterARM::PRIMASK, mask)?;
    let stop = if timeout { ENTRY_FAILED } else { POLL_START };
    run(&mut cpu, reset, stop)?;
    ensure!(
        cpu.reg_read(RegisterARM::CONTROL)? == 0
            && cpu.reg_read(RegisterARM::PRIMASK)? == 1
            && cpu.mem_read_as_vec(SRAM.start, 4)? == [fill; 4],
        "Unexpected handoff state"
    );
    ensure!(
        (word(&cpu, 0x4000_5c58)? & 0x8000 != 0) != timeout,
        "Unexpected D+ state"
    );
    if timeout {
        ensure!(
            word(&cpu, RCC + 0x2c)? & 0x2000 != 0,
            "USB released on clock timeout"
        );
    } else {
        ensure!(
            word(&cpu, 0x4000_5c40)? == 0
                && word(&cpu, 0x4000_6c00)? == 0x4060
                && word(&cpu, 0x4000_6c04)? == 0x2022_bb7f,
            "Expected polled USB and SOF trim"
        );
    }
    Ok(cpu)
}

pub(super) fn run(cpu: &mut Cpu<'_>, start: u64, stop: u64) -> Result<()> {
    let result = cpu.emu_start(start | 1, stop, 2_000_000, 250_000);
    if let Some(error) = cpu.get_data_mut().error.take() {
        bail!("{error}")
    }
    result?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == stop,
        "Unexpected stop at {:#x}",
        cpu.reg_read(RegisterARM::PC)?
    );
    Ok(())
}

//! Minimal peripheral surface for the autonomous ARM guest.
use super::*;

include!(concat!(env!("OUT_DIR"), "/entry-probe.rs"));
pub(super) const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/entry-probe.bin"));
const TIMER: u64 = 0x4000_0400;
const CHANNEL: u64 = 0x4002_0044;
const IDLE_SLOTS: usize = 256;

fn peripheral(
    cpu: &mut Cpu<'_>,
    kind: MemType,
    address: u64,
    width: usize,
    value: u32,
) -> Result<()> {
    ensure!(width == 4, "Unexpected register width at {address:#x}");
    match address {
        RCC | RCC2 => return access(cpu, kind, address, width, value),
        VECTOR_TABLE_REGISTER
        | 0xe000_e010
        | 0x4002_1034
        | 0x4002_1038
        | 0x4002_103c
        | 0x5000_0800
        | 0x5000_0804
        | 0x5000_080c
        | 0x5000_0820 => {}
        0x4002_102c => ensure!(
            kind == MemType::READ || value & !2 == 0,
            "Unexpected reset outside TIM3"
        ),
        TIMER | 0x4000_040c | 0x4000_0414 | 0x4000_0418 | 0x4000_0420 | 0x4000_0424
        | 0x4000_0428 | 0x4000_042c | 0x4000_0434 | 0x4002_0000 | 0x4002_0004 | CHANNEL
        | 0x4002_0048 | 0x4002_004c | 0x4002_0050 | 0x4002_080c => {
            if kind == MemType::WRITE {
                if address == TIMER && value & 1 != 0 {
                    ensure!(
                        word(cpu, RCC + 0x34)? & 4 != 0
                            && word(cpu, RCC + 0x2c)? & 2 == 0
                            && word(cpu, 0x5000_0804)? & 64 == 0
                            && word(cpu, 0x5000_080c)? & 0x3000 == 0,
                        "Invalid GPIOC or TIM3 state"
                    );
                }
                led_bus::access(cpu, address, width, value, IDLE_SLOTS)?;
            }
        }
        _ => bail!("Unexpected entry probe access at {address:#x}"),
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Scenario {
    pub control: u64,
    pub mask: u64,
    pub fill: u8,
    pub fault: Fault,
    pub channel_busy: bool,
}

fn prepare(scenario: &Scenario) -> Result<Cpu<'static>> {
    let state = State {
        fault: scenario.fault,
        waits: ClockWaits {
            hsi16: 4,
            switch: 3,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, state)?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    let base = FLASH_PAGES.start;
    let size = (APPLICATION_START - base + PROBE.len() as u64).next_multiple_of(4096);
    cpu.mem_map(base, size, Prot::READ | Prot::EXEC)?;
    cpu.mem_write(APPLICATION_START, PROBE)?;
    let rw = Prot::READ | Prot::WRITE;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, rw)?;
    cpu.mem_write(
        SRAM.start,
        &vec![scenario.fill; (SRAM.end - SRAM.start) as usize],
    )?;
    for page in [0xe000_e000, 0x4000_0000, 0x4002_0000, RCC, 0x5000_0000] {
        cpu.mem_map(page, 4096, rw)?;
        cpu.add_mem_hook(
            HookType::MEM_READ | HookType::MEM_WRITE,
            page,
            page + 4095,
            |cpu, kind, address, width, value| {
                if let Err(error) = peripheral(cpu, kind, address, width, value as u32) {
                    cpu.get_data_mut().error = Some(error.to_string());
                    let _ = cpu.emu_stop();
                }
                true
            },
        )?;
    }
    cpu.mem_write(RCC, &0x1800u32.to_le_bytes())?;
    cpu.mem_write(RCC2, &0x7f12u32.to_le_bytes())?;
    for register in [0x5000_0800, 0x5000_0804, 0x5000_080c, 0x5000_0820] {
        cpu.mem_write(register, &[0xff; 4])?;
    }
    cpu.mem_write(CHANNEL, &u32::from(scenario.channel_busy).to_le_bytes())?;
    cpu.reg_write(RegisterARM::MSP, SRAM.end - 256)?;
    cpu.reg_write(RegisterARM::PSP, SRAM.end - 512)?;
    cpu.reg_write(RegisterARM::CONTROL, scenario.control)?;
    cpu.reg_write(RegisterARM::PRIMASK, scenario.mask)?;
    cpu.add_code_hook(HOLD_FRAME, HOLD_FRAME, |cpu, _, _| {
        let _ = cpu.emu_stop();
    })?;
    Ok(cpu)
}

pub(super) fn run(
    reference: &[u8],
    scenario: Scenario,
    expected_status: u64,
) -> Result<Vec<Frame>> {
    let vectors = inspect_vectors(PROBE, reference)?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.stack == SRAM.end
            && vectors.end <= FLASH_PAGES.end,
        "Invalid entry probe layout"
    );
    let mut cpu = prepare(&scenario)?;
    let mut pc = vectors.reset;
    let mut frames = Vec::new();
    for _ in 0..=6 {
        let outcome = cpu.emu_start(pc | 1, MARKER_STOP, 5_000_000, 0);
        if let Some(error) = cpu.get_data_mut().error.take() {
            bail!("{error}")
        }
        outcome?;
        let here = cpu.reg_read(RegisterARM::PC)?;
        ensure!(
            cpu.reg_read(RegisterARM::CONTROL)? == 0
                && cpu.reg_read(RegisterARM::PRIMASK)? == 1
                && u64::from(word(&cpu, VECTOR_TABLE_REGISTER)?) == APPLICATION_START
                && word(&cpu, SRAM.start)? == u32::from_le_bytes([scenario.fill; 4]),
            "Invalid reset state"
        );
        ensure!(
            word(&cpu, TIMER)? == 0 && word(&cpu, CHANNEL)? & 1 == u32::from(scenario.channel_busy),
            "Timer or DMA left active or channel ownership changed"
        );
        let argument = cpu.reg_read(RegisterARM::R0)?;
        if here == MARKER_STOP {
            ensure!(
                argument == expected_status && cpu.get_data().led_frames == frames.len() as u64,
                "Unexpected probe status {argument} or unobserved frame"
            );
            return Ok(frames);
        }
        ensure!(
            here == HOLD_FRAME && argument == 6_000_000,
            "Missing delay at {here:#x}"
        );
        frames.push(
            cpu.get_data_mut()
                .led_colors
                .take()
                .context("Delay without a completed LED frame")?,
        );
        // Resume past the checkpoint NOP and execute the complete delay loop.
        ensure!(
            HOLD_LOOP == HOLD_FRAME + 2 && cpu.mem_read_as_vec(HOLD_FRAME, 2)? == [0, 0xbf],
            "Unexpected delay checkpoint"
        );
        pc = HOLD_LOOP;
    }
    bail!("Entry signal did not terminate")
}

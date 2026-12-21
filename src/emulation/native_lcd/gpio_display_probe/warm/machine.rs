//! Isolated Thumb replay with the last stack page and two allowlisted register pages.
use super::*;
use std::{cell::Cell, rc::Rc};

const INPUT: u64 = GPIO + 0x10;
const OUTPUT_TYPE: u64 = GPIO + 4;
const SERIAL_MODES: u32 = 0xcc0;
const CLOCK: u32 = 1 << 3;
const DATA_PIN: u32 = 1 << 5;
const LIMIT: usize = 100_000;

#[derive(Default)]
pub(super) struct Registers {
    pub clock: u32,
    pub modes: u32,
    pub output_type: u32,
    pub levels: u32,
}

#[derive(Default, Clone, Copy, serde::Serialize)]
pub(super) struct Steps {
    pub instructions: usize,
    pub register_writes: usize,
    pub first_command: Option<usize>,
    pub first_data: Option<usize>,
    pub first_half: Option<usize>,
    pub last_byte: Option<usize>,
    pub complete_page: Option<usize>,
}

pub(super) struct Run {
    pub pins: Pins,
    pub steps: Steps,
    pub status: Option<u64>,
}

fn access(
    cpu: &mut Machine<'_>,
    kind: MemType,
    address: u64,
    width: usize,
    value: u32,
    steps: &mut Steps,
) -> Result<()> {
    ensure!(width == 4, "Invalid access width");
    if kind == MemType::WRITE {
        steps.register_writes += 1;
    }
    match (kind, address) {
        (MemType::READ, GPIO_CLOCK | GPIO | OUTPUT_TYPE | INPUT) => Ok(()),
        (MemType::WRITE, GPIO) => {
            let old = u32::from_le_bytes(cpu.mem_read_as_vec(address, 4)?.try_into().unwrap());
            ensure!(
                (old ^ value) & !SERIAL_MODES == 0 && value & SERIAL_MODES == 0x440,
                "Unexpected pin mode change"
            );
            Ok(())
        }
        (MemType::WRITE, SET) => {
            let allowed = CLOCK | DC | DATA_PIN | CS;
            ensure!(
                value & !(allowed | allowed << 16) == 0,
                "Reset or unrelated pin touched"
            );
            let pins = cpu.get_data_mut();
            let edges = pins.edges;
            pins.drive(value)?;
            if edges != pins.edges {
                match pins.edges {
                    8 => steps.first_command = Some(steps.instructions),
                    32 => steps.first_data = Some(steps.instructions),
                    1048 => steps.last_byte = Some(steps.instructions),
                    536 => steps.first_half = Some(steps.instructions),
                    _ => {}
                }
            }
            if pins.bus.transfers.len() == 3 && steps.complete_page.is_none() {
                steps.complete_page = Some(steps.instructions);
            }
            Ok(())
        }
        _ => bail!("Unexpected register access at {address:#x}"),
    }
}

pub(super) fn run(
    reset: u64,
    regs: &Registers,
    mask: u64,
    control: u64,
    fill: u8,
    interrupt_after: Option<usize>,
) -> Result<Run> {
    let mut pins = Pins::default();
    // Initialize the receiver separately. Never count fixture setup as guest activity.
    if regs.levels & (CS | RESET) == CS | RESET {
        pins.drive(CLOCK | CS | RESET | (regs.levels & DC))?;
        pins.bus.reset.clear();
    }
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, pins)?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    let base = FLASH_PAGES.start;
    cpu.mem_map(
        base,
        (APPLICATION_START - base + IMAGE_BYTES.len() as u64).next_multiple_of(4096),
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, IMAGE_BYTES)?;
    let rw = Prot::READ | Prot::WRITE;
    cpu.mem_map(SRAM.end - 4096, 4096, rw)?;
    cpu.mem_write(SRAM.end - 4096, &[fill; 4096])?;
    let count = Rc::new(Cell::new(0usize));
    let counter = count.clone();
    cpu.add_code_hook(APPLICATION_START, FLASH_PAGES.end - 1, move |_, _, _| {
        counter.set(counter.get() + 1)
    })?;
    let progress = Rc::new(std::cell::RefCell::new(Steps::default()));
    for page in [RCC, 0x5000_0000] {
        cpu.mem_map(page, 4096, rw)?;
        let trace = progress.clone();
        let index = count.clone();
        cpu.add_mem_hook(
            HookType::MEM_READ | HookType::MEM_WRITE,
            page,
            page + 4095,
            move |cpu, kind, address, width, value| {
                let mut steps = trace.borrow_mut();
                steps.instructions = index.get();
                if let Err(error) = access(cpu, kind, address, width, value as u32, &mut steps) {
                    cpu.get_data_mut().error = Some(error.to_string());
                    let _ = cpu.emu_stop();
                }
                true
            },
        )?;
    }
    for (addr, v) in [
        (GPIO_CLOCK, regs.clock),
        (GPIO, regs.modes),
        (OUTPUT_TYPE, regs.output_type),
        (INPUT, regs.levels),
    ] {
        cpu.mem_write(addr, &v.to_le_bytes())?;
    }
    cpu.reg_write(RegisterARM::MSP, SRAM.end - 256)?;
    cpu.reg_write(RegisterARM::PSP, SRAM.end - 512)?;
    cpu.reg_write(RegisterARM::CONTROL, control)?;
    cpu.reg_write(RegisterARM::PRIMASK, mask)?;
    cpu.emu_start(
        reset | 1,
        MARKER_STOP,
        2_000_000,
        interrupt_after.unwrap_or(LIMIT),
    )?;
    if let Some(reason) = cpu.get_data_mut().error.take() {
        bail!("{reason}")
    }
    let stopped = cpu.reg_read(RegisterARM::PC)? == MARKER_STOP;
    ensure!(
        cpu.reg_read(RegisterARM::PRIMASK)? == 1 && cpu.get_data().bus.reset.is_empty(),
        "Unexpected reset activity"
    );
    if let Some(limit) = interrupt_after {
        ensure!(!stopped && count.get() == limit, "Interruption missed");
    } else {
        ensure!(stopped, "Did not stop within budget");
    }
    let status = stopped.then_some(cpu.reg_read(RegisterARM::R0)?);
    let mut steps = progress.take();
    steps.instructions = count.get();
    Ok(Run {
        pins: std::mem::take(cpu.get_data_mut()),
        steps,
        status,
    })
}

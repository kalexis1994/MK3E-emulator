//! Minimal RF 07 clock, counter and USB register model. No endpoint or host tokens.
use super::Cpu;
use anyhow::Result;
use unicorn_engine::{HookType, MemType, Prot};

const RCC: u64 = 0x4002_1000;
const RESET: u64 = RCC + 0x2c;
const USB: u64 = 0x4000_5c00;
const PULLUP: u64 = USB + 0x58;
const TIMER: u64 = 0xe000_e010;
const RELOAD: u64 = TIMER + 4;
const CURRENT: u64 = TIMER + 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Fault {
    #[default]
    None,
    CoreClock,
    UsbClock,
    Timer,
}

impl Fault {
    pub fn status(self) -> u64 {
        match self {
            Self::None => 0,
            Self::CoreClock => 1,
            Self::UsbClock => 2,
            Self::Timer => 3,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Model {
    fault: Fault,
    held_reset: bool,
    connected: bool,
    elapsed_ms: u32,
    polls: u32,
    pub timer_active: bool,
    pub invalid: bool,
    pub edges: Vec<u32>,
    pub after_countdown_instructions: u64,
}

impl Model {
    pub fn new(fault: Fault) -> Self {
        Self {
            fault,
            ..Default::default()
        }
    }
    pub fn detached(&self) -> bool {
        self.held_reset && !self.connected
    }
}

fn word(cpu: &Cpu, address: u64) -> u32 {
    let mut bytes = [0; 4];
    cpu.mem_read(address, &mut bytes)
        .expect("Mapped peripheral word");
    u32::from_le_bytes(bytes)
}

fn read(cpu: &mut Cpu, address: u64) -> Option<u32> {
    let value = word(cpu, address);
    let model = cpu.get_data_mut();
    match address {
        RCC => {
            let mut ready = value & !0x800400;
            if value & 0x100 != 0 && model.fault != Fault::CoreClock {
                ready |= 0x400;
            }
            if value & 0x400000 != 0 && model.fault != Fault::UsbClock {
                ready |= 0x800000;
            }
            Some(ready)
        }
        0x4002_1008 => Some((value & !0x38) | ((value & 7) << 3)),
        TIMER if model.timer_active => {
            model.polls += 1;
            if model.polls.is_multiple_of(3) && !(model.fault == Fault::Timer && model.connected) {
                model.elapsed_ms += 1;
                Some(5 | 0x10000)
            } else {
                Some(5)
            }
        }
        RESET | 0x4002_103c | 0x4002_1058 | PULLUP => Some(value),
        _ => None,
    }
}

fn write(cpu: &mut Cpu, address: u64, value: u32) -> bool {
    match address {
        RCC | 0x4002_1008 | 0x4002_103c | 0x4002_1058 => true,
        RESET => {
            let held = value & 0x2000 != 0;
            if !held
                && (word(cpu, RCC) & 0xc00000 != 0xc00000
                    || word(cpu, RCC + 0x58) & 0x3000 != 0
                    || word(cpu, RCC + 0x3c) & 0x2000 == 0)
            {
                return false;
            }
            if held {
                cpu.mem_write(PULLUP, &[0; 4]).expect("Mapped pull-up");
                cpu.get_data_mut().connected = false;
            }
            cpu.get_data_mut().held_reset = held;
            true
        }
        RELOAD => value == 15999,
        CURRENT => value == 0,
        TIMER => {
            if value != 0
                && (value != 5
                    || word(cpu, RELOAD) != 15999
                    || word(cpu, RCC) & 0x3d00 != 0x500
                    || word(cpu, RCC + 8) & 0x7f3f != 0)
            {
                return false;
            }
            cpu.get_data_mut().timer_active = value == 5;
            true
        }
        0x4000_5c40 => value <= 1 && !cpu.get_data().held_reset,
        0x4000_5c44 => value == 0,
        PULLUP => {
            if word(cpu, USB + 0x40) != 0 || value & !0x8000 != 0 {
                return false;
            }
            let state = cpu.get_data_mut();
            if state.held_reset || !state.timer_active {
                return false;
            }
            if state.connected != (value != 0) {
                state.connected = value != 0;
                state.edges.push(state.elapsed_ms);
            }
            true
        }
        _ => false,
    }
}

pub(super) fn install(cpu: &mut Cpu, warm: bool) -> Result<()> {
    for page in [RCC, USB & !4095, TIMER & !4095] {
        cpu.mem_map(page, 4096, Prot::READ | Prot::WRITE)?;
        cpu.add_mem_hook(
            HookType::MEM_WRITE | HookType::MEM_READ,
            page,
            page + 4095,
            |cpu, kind, address, width, value| {
                let valid = width == 4
                    && match kind {
                        MemType::READ => read(cpu, address).is_some_and(|data| {
                            cpu.mem_write(address, &data.to_le_bytes()).is_ok()
                        }),
                        MemType::WRITE => write(cpu, address, value as u32),
                        _ => false,
                    };
                if !valid {
                    cpu.get_data_mut().invalid = true;
                    let _ = cpu.emu_stop();
                }
                valid
            },
        )?;
    }
    if warm {
        for (address, value) in [
            (RCC, 0x1800u32),
            (RCC + 8, 0x7f12),
            (RCC + 0x58, 0x2000),
            (RCC + 0x3c, 0x2000),
            (PULLUP, 0x8000),
        ] {
            cpu.mem_write(address, &value.to_le_bytes())?;
        }
        cpu.get_data_mut().connected = true;
    }
    Ok(())
}

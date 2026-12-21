//! Per-instruction counters for a separate build 746 replay. GUI runs have no such hooks.
use super::super::{
    cortex_m::Processor,
    hardware_hooks::stop_on_error,
    lcd_bus,
    lcd_trace::{DPLUS_PULLUP, USB_BCDR},
};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::{cell::RefCell, rc::Rc};
use unicorn_engine::{HookType, RegisterARM};

const RCC: u64 = 0x4002_1000;
const CLOCK_SELECT: u64 = RCC + 8;
const PLL: u64 = RCC + 12;
const APB_ENABLE: u64 = RCC + 0x3c;
const SYSTICK: u64 = 0xe000_e010;
const RELOAD: u64 = SYSTICK + 4;
const NVIC_ENABLE: u64 = 0xe000_e100;

#[derive(Serialize)]
pub(super) struct Event {
    pub name: &'static str,
    pub instructions: u64,
    pub pc: String,
    pub value: u32,
}

#[derive(Default, Serialize)]
pub(super) struct Observation {
    pub events: Vec<Event>,
    pub instructions: u64,
    pub copied_words: u64,
    pub cleared_words: u64,
    pub lcd_bytes: u64,
    pub timer_entries: u64,
    pub attached: bool,
    #[serde(skip)]
    mask: Option<u32>,
}

impl Observation {
    fn mark(&mut self, name: &'static str, pc: u64, value: u32) {
        self.events.push(Event {
            name,
            pc: format!("{pc:08X}"),
            instructions: self.instructions,
            value,
        });
    }

    fn instruction(&mut self, pc: u64, mask: u32) {
        if self.mask != Some(mask) {
            self.mark("primask", pc, mask);
            self.mask = Some(mask);
        }
        if pc == RUN_CONSTRUCTORS.address {
            self.mark("constructors", pc, 0);
        } else if pc == MAIN.address {
            self.mark("main", pc, 0);
        }
        match pc {
            0x0800_8dd2 => self.copied_words += 1,
            0x0800_8de6 => self.cleared_words += 1,
            0x0800_83a4 => self.timer_entries += 1,
            0x0800_9634 | 0x0800_9644 => self.mark("delay_start", pc, 0),
            0x0800_9638 | 0x0800_9648 => self.mark("delay_end", pc, 0),
            _ => {}
        }
        self.instructions += 1;
    }

    fn store(&mut self, pc: u64, address: u64, value: u32) {
        match address {
            RCC if value & (1 << 22) != 0
                && !self.events.iter().any(|e| e.name == "hsi48_request") =>
            {
                self.mark("hsi48_request", pc, value)
            }
            lcd_bus::SPI if value & 0x40 == 0 => self.mark("spi_config", pc, value),
            CLOCK_SELECT => self.mark("clock_request", pc, value),
            PLL => self.mark("pll_config", pc, value),
            APB_ENABLE if value & (1 << 13) != 0 => self.mark("usb_clock_gate", pc, value),
            SYSTICK => self.mark("systick_control", pc, value),
            RELOAD => self.mark("systick_reload", pc, value),
            NVIC_ENABLE => self.mark("enable_irq", pc, value),
            lcd_bus::SPI if value & 0x40 != 0 => self.mark("spi_enabled", pc, value),
            lcd_bus::DATA => {
                self.lcd_bytes += 1;
                if self.lcd_bytes == 1 {
                    self.mark("first_lcd_byte", pc, 1);
                }
                if self.lcd_bytes == 2107 {
                    self.mark("last_lcd_byte", pc, 2107);
                }
            }
            USB_BCDR if value & DPLUS_PULLUP != 0 => {
                self.mark("usb_pullup", pc, value);
                self.attached = true;
            }
            _ => {}
        }
    }

    pub fn verify(&self) -> Result<()> {
        ensure!(
            self.copied_words * 4 == INITIALIZED_DATA.end - INITIALIZED_DATA.start
                && self.cleared_words * 4 == ZEROED_DATA.end - ZEROED_DATA.start,
            "Reset loop counts disagree with memory layout"
        );
        ensure!(
            self.attached && self.lcd_bytes == 2107 && self.timer_entries == 12,
            "Missing stock display or tick sequence"
        );
        Ok(())
    }
}

pub(super) fn install(cpu: &mut Processor) -> Result<Rc<RefCell<Observation>>> {
    let output = Rc::new(RefCell::new(Observation::default()));
    let counter = output.clone();
    cpu.add_code_hook(APPLICATION_START, FLASH_PAGES.end - 1, move |cpu, pc, _| {
        let mut state = counter.borrow_mut();
        if !state.attached {
            let result = (|| -> Result<()> {
                if pc == 0x0801_2618 {
                    state.mark("clock_readback", pc, cpu.reg_read(RegisterARM::R2)? as u32);
                }
                state.instruction(pc, cpu.reg_read(RegisterARM::PRIMASK)? as u32);
                Ok(())
            })();
            stop_on_error(cpu, result);
        }
    })?;
    for (start, end) in [
        (RCC, RCC + 0x3f),
        (SYSTICK, NVIC_ENABLE),
        (lcd_bus::SPI, lcd_bus::DATA),
        (USB_BCDR, USB_BCDR),
    ] {
        let state = output.clone();
        cpu.add_mem_hook(
            HookType::MEM_WRITE,
            start,
            end,
            move |cpu, _, addr, _, value| {
                let mut state = state.borrow_mut();
                if !state.attached {
                    let result = cpu
                        .reg_read(RegisterARM::PC)
                        .map(|pc| state.store(pc, addr, value as u32));
                    stop_on_error(cpu, result.map_err(Into::into));
                }
                true
            },
        )?;
    }
    Ok(output)
}

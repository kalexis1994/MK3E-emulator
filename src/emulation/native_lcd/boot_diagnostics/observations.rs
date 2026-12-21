//! Observe guest instructions only. Memory seeded by the host is not a milestone.
use super::*;
use serde::Serialize;
use std::{cell::RefCell, rc::Rc};

const FIRST_FACTORY_READ: u64 = 0x1fff_75e0;
const USB_CONTROL: u64 = 0x4000_5c40;
const USB_PULLUP: u64 = 0x4000_5c58;

#[derive(Serialize)]
pub(super) struct Event {
    pub stage: &'static str,
    pc: String,
    completed_lcd_transfers: usize,
    interrupts_masked: bool,
}

#[derive(Clone, Default)]
pub(super) struct Trace(Rc<RefCell<Vec<Event>>>);

impl Trace {
    fn mark(&self, cpu: &mut Cpu<'_>, stage: &'static str) -> Result<()> {
        let mut events = self.0.borrow_mut();
        if !events.iter().any(|event| event.stage == stage) {
            events.push(Event {
                stage,
                pc: format!("0x{:08X}", cpu.reg_read(RegisterARM::PC)?),
                completed_lcd_transfers: cpu.get_data().bus.transfers.len(),
                interrupts_masked: cpu.reg_read(RegisterARM::PRIMASK)? != 0,
            });
        }
        Ok(())
    }

    pub(super) fn install(cpu: &mut Cpu<'static>, stop_at_factory: bool) -> Result<Self> {
        let trace = Trace::default();
        for (address, kind, stage) in [
            (VECTOR_TABLE_REGISTER, HookType::MEM_WRITE, "vtor"),
            (DATA, HookType::MEM_WRITE, "first_spi_byte"),
            (FIRST_FACTORY_READ, HookType::MEM_READ, "flash_size_read"),
            (USB_CONTROL, HookType::MEM_WRITE, "usb_core"),
            (USB_PULLUP, HookType::MEM_WRITE, "dplus_requested"),
        ] {
            let observer = trace.clone();
            cpu.add_mem_hook(kind, address, address, move |cpu, _, _, _, value| {
                if address == USB_PULLUP && value & 0x8000 == 0 {
                    return true;
                }
                if let Err(error) = observer.mark(cpu, stage) {
                    cpu.get_data_mut().error = Some(error.to_string());
                    let _ = cpu.emu_stop();
                } else if stop_at_factory && address == FIRST_FACTORY_READ {
                    let _ = cpu.emu_stop();
                }
                true
            })?;
        }
        Ok(trace)
    }

    pub(super) fn finish(self, cpu: &mut Cpu<'_>, idle: bool) -> Result<Vec<Event>> {
        if idle {
            self.mark(cpu, "idle")?;
        }
        Ok(std::mem::take(&mut *self.0.borrow_mut()))
    }
}

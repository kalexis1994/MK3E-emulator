//! Minimal virtual Cortex-M board for the lab's own firmware. No Arturia hooks.
use super::board_layout::PORT;
use crate::firmware::memory_layout::{APPLICATION_START, SRAM};
use anyhow::{Context, Result, ensure};
use unicorn_engine::{Arch, ArmCpuModel, Mode, Prot, RegisterARM, Unicorn};

const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/custom-firmware.bin"));
const FLASH_BYTES: u64 = 128 * 1024;
const SUPERVISOR_CALL: u32 = 2;

pub(super) struct Processor {
    cpu: Unicorn<'static, Option<u32>>,
    resume_at: u64,
}

impl Processor {
    pub fn power_on() -> Result<Self> {
        ensure!(
            (8..=FLASH_BYTES as usize).contains(&IMAGE.len()),
            "Invalid custom image size"
        );
        let vector = |offset| {
            u64::from(u32::from_le_bytes(
                IMAGE[offset..offset + 4].try_into().unwrap(),
            ))
        };
        let stack = vector(0);
        let reset = vector(4);
        ensure!(
            stack == SRAM.end
                && reset & 1 != 0
                && (APPLICATION_START + 8..APPLICATION_START + IMAGE.len() as u64)
                    .contains(&(reset & !1)),
            "Invalid custom reset vectors"
        );
        let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, None)?;
        cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
        cpu.mem_map(
            APPLICATION_START & !0xfff,
            FLASH_BYTES + 4096,
            Prot::READ | Prot::EXEC,
        )?;
        cpu.mem_write(APPLICATION_START, IMAGE)?;
        cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, Prot::READ | Prot::WRITE)?;
        cpu.mem_map(u64::from(PORT), 4096, Prot::READ | Prot::WRITE)?;
        cpu.reg_write(RegisterARM::SP, stack)?;
        cpu.add_intr_hook(|cpu, exception| {
            *cpu.get_data_mut() = Some(exception);
            let _ = cpu.emu_stop();
        })?;
        Ok(Self {
            cpu,
            resume_at: reset,
        })
    }

    pub fn run_to_input_wait(&mut self) -> Result<()> {
        self.cpu
            .emu_start(
                self.resume_at | 1,
                APPLICATION_START + FLASH_BYTES,
                0,
                500_000,
            )
            .context("Executing the custom ARM image")?;
        self.resume_at = self.cpu.reg_read(RegisterARM::PC)?;
        let exception = self.cpu.get_data_mut().take();
        ensure!(
            exception == Some(SUPERVISOR_CALL),
            "Custom guest stopped at {:#010X} without yielding (exception {exception:?})",
            self.resume_at
        );
        Ok(())
    }

    pub fn write(&mut self, address: u32, bytes: &[u8]) -> Result<()> {
        self.cpu.mem_write(u64::from(address), bytes)?;
        Ok(())
    }

    pub fn write_word(&mut self, address: u32, value: u32) -> Result<()> {
        Ok(self
            .cpu
            .mem_write(u64::from(address), &value.to_le_bytes())?)
    }

    pub fn read<const N: usize>(&self, address: u32) -> Result<[u8; N]> {
        let mut bytes = [0; N];
        self.cpu.mem_read(u64::from(address), &mut bytes)?;
        Ok(bytes)
    }
}

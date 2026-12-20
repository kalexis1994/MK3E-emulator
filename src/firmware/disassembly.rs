use super::{ApplicationImage, memory_layout::*};
use anyhow::{Result, ensure};
use capstone::prelude::*;

impl ApplicationImage {
    pub fn disassemble(&self, address: u64, count: usize) -> Result<String> {
        let range = APPLICATION_START..APPLICATION_START + self.payload.len() as u64;
        ensure!(
            range.contains(&address) && address.is_multiple_of(2),
            "Expected an aligned address in the application"
        );
        ensure!((1..=1024).contains(&count), "Choose 1 to 1024 instructions");
        let decoder = Capstone::new()
            .arm()
            .mode(arch::arm::ArchMode::Thumb)
            .extra_mode([arch::arm::ArchExtraMode::MClass].into_iter())
            .build()?;
        let offset = (address - APPLICATION_START) as usize;
        let instructions = decoder.disasm_count(&self.payload[offset..], address, count)?;
        Ok(instructions
            .iter()
            .map(|instruction| {
                format!(
                    "{:08X}   {:7} {}",
                    instruction.address(),
                    instruction.mnemonic().unwrap_or_default(),
                    instruction.op_str().unwrap_or_default()
                )
            })
            .collect::<Vec<_>>()
            .join("\n"))
    }
}

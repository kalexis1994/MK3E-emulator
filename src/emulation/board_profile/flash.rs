//! Build 746 data flash observations. All storage and device ID words are virtual.
use crate::{
    emulation::{
        board::initialize_board,
        cortex_m::{invoke, read_word},
        settings_flash,
        user_program::{self, UserProgram},
    },
    firmware::{ApplicationImage, memory_layout::*, routines::Routine},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc};
use unicorn_engine::{HookType, RegisterARM};

const PAGE_FOR_ADDRESS: Routine = Routine {
    name: "PAGE_FOR_ADDRESS",
    address: 0x0800_e880,
};
const ADDRESS_FOR_PAGE: Routine = Routine {
    name: "ADDRESS_FOR_PAGE",
    address: 0x0800_e874,
};
const CONTROL: u64 = 0x4002_2014;
const PACKAGE: u64 = 0x1fff_7500;
const CAPACITY: u64 = 0x1fff_75e0;
const OPTIONS: u64 = 0x4002_2020;
const BANK_SPLIT: u32 = 1 << 21;

pub(in crate::emulation) fn storage_experiment(
    image: &ApplicationImage,
) -> Result<(Value, Vec<u8>)> {
    let mut cpu = initialize_board(image)?;
    settings_flash::install(
        &mut cpu,
        APPLICATION_START + image.bytes().len() as u64,
        None,
    )?;
    let operations = Rc::new(RefCell::new(Vec::new()));
    // Record the guest's raw stores, independently of the emulator's page arithmetic.
    for (first, last) in [(CONTROL, CONTROL), (FLASH_PAGES.end, FLASH_END - 1)] {
        let trace = operations.clone();
        cpu.add_mem_hook(
            HookType::MEM_WRITE,
            first,
            last,
            move |_, _, addr, width, value| {
                if addr != CONTROL || value & (1 << 16) != 0 {
                    trace.borrow_mut().push((addr, width, value as u32));
                }
                true
            },
        )?;
    }
    let mut saves = Vec::new();
    for slot in 1..=6u8 {
        let dest = u64::from(read_word(
            &cpu,
            USER_PROGRAM_ADDRESSES + 4 * u64::from(slot - 1),
        )?);
        let before = settings_flash::snapshot(&cpu)?;
        let record = UserProgram {
            slot,
            name: format!("Lab {slot}"),
            encoder_cc: None,
            knob_cc: None,
            fader_cc: None,
            pad_channel: None,
            pad_notes: None,
        };
        user_program::store(&mut cpu, &record)?;
        let after = settings_flash::snapshot(&cpu)?;
        let writes = operations.take();
        ensure!(
            writes.len() >= 2,
            "Missing flash operations for slot {slot}"
        );
        let (reg, width, command) = writes[0];
        ensure!(
            reg == CONTROL && width == 4 && command & 7 == 2,
            "Expected one page erase"
        );
        let data = &writes[1..];
        let start = data[0].0;
        ensure!(
            data.iter()
                .enumerate()
                .all(|(n, &(addr, w, _))| addr == start + n as u64 * 4 && w == 4),
            "Non-contiguous stores in stock save, slot {slot}, {} writes",
            data.len()
        );
        let bytes = data.len() * 4;
        ensure!(before != after, "Program save changed no data");
        ensure!(
            bytes == 2048 && start.is_multiple_of(2048) && (start..start + 2048).contains(&dest),
            "Unexpected stock slot write extent"
        );
        let offset = (dest - FLASH_PAGES.end) as usize;
        ensure!(
            before[..offset] == after[..offset]
                && before[offset + 1024..] == after[offset + 1024..],
            "Neighbor record changed"
        );
        saves.push(
            json!({"slot":slot,"record":format!("{dest:#010X}"),"page_number":command>>3&127,
            "bank_bit":command>>13&1,"program_start":format!("{start:#010X}"),
            "program_bytes":bytes,"neighbor_unchanged":true}),
        );
    }

    // Call only the pure address conversion routines under alternate, synthetic
    // factory values. No storage operations occur under the alternate profiles.
    let mut profiles = Vec::new();
    for (kib, sales, option) in [(256u32, 1u32, 0u32), (256, 1, BANK_SPLIT), (512, 2, 0)] {
        cpu.mem_write(PACKAGE, &(sales << 24).to_le_bytes())?;
        cpu.mem_write(CAPACITY, &kib.to_le_bytes())?;
        cpu.mem_write(OPTIONS, &option.to_le_bytes())?;
        let mut indices = Vec::new();
        for address in [
            APPLICATION_START,
            APPLICATION_START + image.bytes().len() as u64 - 1,
            USER_PROGRAM_STORAGE.start,
            0x0803_e800,
        ] {
            invoke(&mut cpu, PAGE_FOR_ADDRESS, &[0, address as u32])?;
            let page = cpu.reg_read(RegisterARM::R0)?;
            indices.push(page);
        }
        profiles.push(
            json!({"synthetic_kib":kib,"sales_type":sales,"dual_bank_option":option!=0,
            "application_first":indices[0],"application_last":indices[1],
            "user_storage_start":indices[2],"settings":indices[3]}),
        );
    }
    let mut bases = Vec::new();
    for page in [15, 16] {
        invoke(&mut cpu, ADDRESS_FOR_PAGE, &[0, page])?;
        bases.push(cpu.reg_read(RegisterARM::R0)?);
    }
    ensure!(
        bases[0] == APPLICATION_START && bases[1] > bases[0],
        "Unexpected page conversion"
    );
    let programs = cpu.mem_read_as_vec(
        USER_PROGRAM_STORAGE.start,
        (USER_PROGRAM_STORAGE.end - USER_PROGRAM_STORAGE.start) as usize,
    )?;
    Ok((
        json!({"source":"stock application in Unicorn, synthetic capacity and package words",
        "page_stride":bases[1]-bases[0],"saves":saves,"address_conversion":profiles,
        "loader_erase_policy_observed":false,"actual_capacity_confirmed":false}),
        programs,
    ))
}

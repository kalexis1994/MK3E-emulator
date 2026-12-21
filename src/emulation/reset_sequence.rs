use super::cortex_m::{Processor, create_processor, read_word, run_until};
use crate::firmware::{ApplicationImage, memory_layout::*, routines::*};
use anyhow::{Result, ensure};

pub(super) fn boot_to_main(image: &ApplicationImage) -> Result<Processor> {
    boot_with_survey(image, false)
}

pub(super) fn boot_with_survey(image: &ApplicationImage, survey: bool) -> Result<Processor> {
    boot_on(create_processor(image)?, image, survey)
}

pub(super) fn boot_on(
    mut cpu: Processor,
    image: &ApplicationImage,
    survey: bool,
) -> Result<Processor> {
    if survey {
        cpu.get_data_mut().visited_blocks = vec![false; image.bytes().len().div_ceil(2)];
        cpu.add_block_hook(
            APPLICATION_START,
            APPLICATION_START + image.bytes().len() as u64 - 1,
            |cpu, address, _| {
                cpu.get_data_mut().visited_blocks[((address - APPLICATION_START) / 2) as usize] =
                    true;
            },
        )?;
    }
    // A nonzero initial pattern makes a skipped BSS clear observable.
    let bss_size = (ZEROED_DATA.end - ZEROED_DATA.start) as usize;
    cpu.mem_write(ZEROED_DATA.start, &vec![0xA5; bss_size])?;
    run_until(&mut cpu, image.reset_vector(), RUN_CONSTRUCTORS.address)?;
    let data_size = (INITIALIZED_DATA.end - INITIALIZED_DATA.start) as usize;
    ensure!(
        u64::from(read_word(&cpu, VECTOR_TABLE_REGISTER)?) == APPLICATION_START,
        "Vector table mismatch"
    );
    ensure!(
        cpu.mem_read_as_vec(INITIAL_DATA_SOURCE, data_size)?
            == cpu.mem_read_as_vec(INITIALIZED_DATA.start, data_size)?,
        "Initialized data mismatch"
    );
    ensure!(
        cpu.mem_read_as_vec(ZEROED_DATA.start, bss_size)?
            .iter()
            .all(|byte| *byte == 0),
        "BSS was not cleared"
    );

    run_until(&mut cpu, RUN_CONSTRUCTORS.address, MAIN.address)?;
    for (pointer, expected) in [
        (ACTIVE_BUFFER_POINTER, STARTUP_BUFFER),
        (BITMAP_BUFFER_POINTER, FRAMEBUFFER),
        (DRAWING_BITMAP_POINTER, BITMAP),
    ] {
        ensure!(
            read_word(&cpu, pointer)? == expected,
            "Unexpected display pointer at 0x{pointer:08X}"
        );
    }
    Ok(cpu)
}

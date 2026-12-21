//! Read-only build 746 experiments on independent Unicorn instances.
use crate::{
    emulation::{Rgb, cortex_m::*, peripheral_registers, scheduler},
    firmware::{ApplicationImage, memory_layout::*, routines::*},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use unicorn_engine::RegisterARM::*;

const RCC: u64 = 0x4002_1000;
const SELECT: u64 = RCC + 0x58;
const GPIOC: u64 = 0x5000_0800;
const TIM3: u64 = 0x4000_0400;
const DMA4: u64 = 0x4002_0044;
const LED_CONTROLLER: u64 = 0x2000_73d8;
const LED_SERVICE: Routine = Routine {
    name: "LED_SERVICE",
    address: 0x0800_e250,
};

pub(super) fn inspect(image: &ApplicationImage, cpu: &mut Processor) -> Result<Value> {
    // Read peripheral state before any synthetic input or scheduler pass.
    let mut handoff = Vec::new();
    for (selection, control, masked) in [(0u32, 0, 0), (1, 2, 1), (2, 0, 1)] {
        let mut test = create_processor(image)?;
        peripheral_registers::install(&mut test)?;
        test.reg_write(MSP, SRAM.end - 256)?;
        test.reg_write(PSP, SRAM.end - 512)?;
        test.reg_write(CONTROL, control)?;
        test.reg_write(PRIMASK, masked)?;
        test.mem_write(SRAM.start, &[0xa5; 4])?;
        test.mem_write(SELECT, &(selection << 12).to_le_bytes())?;
        run_until(&mut test, image.reset_vector(), RUN_CONSTRUCTORS.address)?;
        let first = read_word(&test, SRAM.start)?;
        ensure!(
            first == 0xa5a5_a5a5
                && read_word(&test, VECTOR_TABLE_REGISTER)? as u64 == APPLICATION_START,
            "Application handoff mismatch"
        );
        let sp = test.reg_read(SP)?;
        let mode = test.reg_read(CONTROL)?;
        let mask = test.reg_read(PRIMASK)?;
        run_until(&mut test, RUN_CONSTRUCTORS.address, START_SCHEDULER.address)?;
        handoff.push(json!({"initial_control":control,"initial_primask":masked,
            "before_constructors":{"sp":format!("0x{sp:08X}"),"control":mode,"primask":mask,"first_sram_word_preserved":true},
            "usbsel_in":selection,"usbsel_at_scheduler":read_word(&test,SELECT)?>>12&3,
            "usbsel_writes":test.get_data().trace.register_accesses.get("0x40021058").map_or(0,|a|a.writes)}));
    }
    let clocks = json!({
        "rcc_cr_includes_synthetic_ready":format!("{:#010X}",read_word(cpu,RCC)?),
        "pllcfgr":format!("{:#010X}",read_word(cpu,RCC+12)?),
        "cfgr":format!("{:#010X}",read_word(cpu,RCC+8)?),
        "systick_reload":read_word(cpu,0xe000_e014)?,
        "hsi48_requested":read_word(cpu,RCC)?&(1<<22)!=0,
        "usb_gate":read_word(cpu,RCC+0x3c)?&(1<<13)!=0,
        "crs_gate":read_word(cpu,RCC+0x3c)?&(1<<16)!=0,
        "usbsel":(read_word(cpu,SELECT)?>>12)&3,
        "dppu":read_word(cpu,0x4000_5c58)?&0x8000!=0
    });
    let matrix = matrix(cpu)?;
    let leds = lights(cpu)?;
    Ok(
        json!({"application_entry":handoff,"bootloader_present":false,"clocks":clocks,
        "matrix":matrix,"leds":leds,"physical_verification":false}),
    )
}

fn matrix(cpu: &mut Processor) -> Result<Value> {
    let selector = read_word(cpu, KEY_SCANNER + 4)? as u64;
    let input = read_word(cpu, KEY_SCANNER + 8)? as u64;
    let table = read_word(cpu, KEY_SCANNER + 28)? as u64;
    ensure!(
        selector == GPIOC && input == 0x5000_0c00 && read_word(cpu, KEY_SCANNER + 32)? & 255 == 16,
        "Scanner descriptor mismatch"
    );
    let ctx = cpu.context_init()?;
    let mut masks = [0; 16];
    cpu.mem_write(input + 16, &u32::MAX.to_le_bytes())?;
    for n in 0..16 {
        let row = (n + 1) % 16;
        invoke(cpu, SAMPLE_KEY_ROW, &[KEY_SCANNER as u32])?;
        let command = read_word(cpu, selector + 24)?;
        ensure!(
            command == read_word(cpu, table + 4 * row as u64)?
                && command & 0xffff ^ (command >> 16) == 0x2f
                && command & 0xffff & (command >> 16) == 0,
            "Row select mismatch"
        );
        masks[row] = command & 65535;
    }
    cpu.context_restore(&ctx)?;
    Ok(
        json!({"selector":"GPIOC_BSRR","input":"GPIOD_IDR","row_levels":masks,
        "table":format!("{table:#010X}"),"tim14_prescaler":read_word(cpu,0x40002028)?,
        "tim14_reload":read_word(cpu,0x4000202c)?}),
    )
}

fn lights(cpu: &mut Processor) -> Result<Value> {
    let colors = std::array::from_fn(|index| {
        let id = index as u8;
        Rgb(id + 1, 63 - id, id ^ 42)
    });
    encode_lights(cpu, &colors)
}

pub(in crate::emulation) fn encode_lights(
    cpu: &mut Processor,
    colors: &[Rgb; 36],
) -> Result<Value> {
    let ctx = cpu.context_init()?;
    let mut order = [0u8; 36];
    for slot in 0..36 {
        let entry = LIGHT_ROUTING_TABLE + slot * 8;
        let id = read_word(cpu, entry + 4)?;
        ensure!(
            id & 65535 == slot as u32 && id >> 16 < 36,
            "LED slot mismatch"
        );
        let id = (id >> 16) as u8;
        order[slot as usize] = id;
        let Rgb(red, green, blue) = colors[id as usize];
        let rgb = [red, green, blue];
        cpu.mem_write(TEXT_SCRATCH as u64, &rgb)?;
        invoke(cpu, ROUTE_LIGHT_BY_ID, &[0, id.into(), TEXT_SCRATCH])?;
    }
    // The model has no earlier DMA completion. Set only the emulated task's
    // state byte to idle, then let the original encoder build its own frame.
    cpu.mem_write(LED_CONTROLLER + 12, &[0])?;
    invoke(cpu, LED_SERVICE, &[LED_CONTROLLER as u32])?;
    cpu.context_restore(&ctx)?;
    scheduler::attach_clock(cpu, 1)?;
    scheduler::advance(cpu, 40)?;
    let source = read_word(cpu, DMA4 + 12)? as u64;
    let count = read_word(cpu, DMA4 + 4)?;
    let target = read_word(cpu, DMA4 + 8)? as u64;
    ensure!(
        source == LED_CONTROLLER + 0x130 && count == 1034 && target == TIM3 + 0x34,
        "Unexpected LED DMA transfer"
    );
    let bytes = cpu.mem_read_as_vec(source, count as usize * 2)?;
    let pulses: Vec<_> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    ensure!(
        pulses[0] == 19 && pulses[1..170].iter().all(|&x| x == 0),
        "LED prefix changed"
    );
    for (chunk, id) in pulses[170..].chunks_exact(24).zip(order) {
        let Rgb(red, green, blue) = colors[id as usize];
        for (bits, component) in chunk.chunks_exact(8).zip([green, red, blue]) {
            for (i, &pulse) in bits.iter().enumerate() {
                ensure!(
                    pulse == if component & (128 >> i) != 0 { 39 } else { 19 },
                    "GRB mismatch at lamp {id}"
                );
            }
        }
    }
    let mode = (read_word(cpu, GPIOC)? >> 12) & 3;
    let af = (read_word(cpu, GPIOC + 32)? >> 24) & 15;
    ensure!(
        mode == 2 && af == 1 && read_word(cpu, 0x4002080c)? == 32,
        "LED pin or DMA routing mismatch"
    );
    Ok(
        json!({"id_by_slot":order.as_slice(),"format":"GRB MSB first","verified_data_bits":864,
        "prefix":[19,0],"low_prefix_slots":169,"compare_ticks":[19,39],
        "timer_reload":read_word(cpu,TIM3+44)?,"timer_prescaler":read_word(cpu,TIM3+40)?,
        "dma_channel":4,"dmamux_request":32,"halfwords":count,"source":format!("{source:#010X}"),
        "target":"TIM3_CCR1","pin":"PC6 AF1","exact_led_part_confirmed":false}),
    )
}

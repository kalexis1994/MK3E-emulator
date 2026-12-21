//! RF 07. Execute the linked guest up to its first peripheral access, then
//! supply clock readiness and SysTick wraps. Only the guest decides when to attach.
mod peripherals;
use crate::firmware::{
    ApplicationImage,
    memory_layout::{APPLICATION_START, FLASH_PAGES, SRAM},
    package_audit::startup::inspect_vectors,
};
use anyhow::{Result, ensure};
use peripherals::{Fault, Model};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use unicorn_engine::{Arch, ArmCpuModel, HookType, Mode, Prot, RegisterARM, Unicorn};

include!(concat!(env!("OUT_DIR"), "/port-pulse-probe.rs"));
const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/port-pulse-probe.bin"));
type Cpu<'a> = Unicorn<'a, Model>;
const EXPECTED_MS: [u32; 10] = [602, 632, 882, 942, 1292, 1322, 1572, 1602, 1952, 2012];

fn recorded_entry(
    reset: u64,
    warm: bool,
    control: u32,
    mask: u32,
    fault: Fault,
) -> Result<Cpu<'static>> {
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, Model::new(fault))?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    let base = FLASH_PAGES.start;
    cpu.mem_map(
        base,
        (APPLICATION_START - base + PROBE.len() as u64).next_multiple_of(4096),
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, PROBE)?;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, Prot::READ | Prot::WRITE)?;
    let mut ram = vec![if warm { 0xa5 } else { 0x5a }; (SRAM.end - SRAM.start) as usize];
    cpu.mem_write(SRAM.start, &ram)?;
    let msp = SRAM.end as u32 - 256;
    let psp = msp - 256;
    cpu.reg_write(RegisterARM::MSP, msp.into())?;
    cpu.reg_write(RegisterARM::PSP, psp.into())?;
    cpu.reg_write(RegisterARM::CONTROL, control.into())?;
    cpu.reg_write(RegisterARM::PRIMASK, mask.into())?;
    cpu.emu_start(reset, ENTRY_COMMITTED, 500_000, 64)?;
    let words = [
        u32::from_le_bytes(*b"RF07"),
        mask,
        control,
        0,
        msp,
        psp,
        if control == 0 { msp } else { psp },
        u32::from_le_bytes(*b"DONE"),
    ];
    for (dest, word) in ram[4..36].chunks_exact_mut(4).zip(words) {
        dest.copy_from_slice(&word.to_le_bytes());
    }
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == ENTRY_COMMITTED
            && cpu.reg_read(RegisterARM::R6)? == 7
            && cpu.reg_read(RegisterARM::PRIMASK)? == 1
            && cpu.mem_read_as_vec(SRAM.start, ram.len())? == ram,
        "RF 07 missed entry checkpoint"
    );
    // Any further SRAM store must be confined to the top 4 KiB of the stack.
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        SRAM.start,
        SRAM.end - 4097,
        |cpu, _, _, _, _| {
            cpu.get_data_mut().invalid = true;
            false
        },
    )?;
    Ok(cpu)
}

fn run(reset: u64, warm: bool, control: u32, mask: u32, fault: Fault) -> Result<Vec<u32>> {
    let mut cpu = recorded_entry(reset, warm, control, mask, fault)?;
    peripherals::install(&mut cpu, warm)?;
    cpu.emu_start(ENTRY_COMMITTED | 1, PULSE_STOP, 3_000_000, 500_000)?;
    let state = cpu.get_data();
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == PULSE_STOP
            && !state.invalid
            && cpu.reg_read(RegisterARM::R0)? == fault.status()
            && cpu.reg_read(RegisterARM::PRIMASK)? == 1
            && cpu.reg_read(RegisterARM::CONTROL)? == 0,
        "RF 07 stop mismatch for {fault:?}: {state:?}, PC {:#x}, status {}",
        cpu.reg_read(RegisterARM::PC)?,
        cpu.reg_read(RegisterARM::R0)?
    );
    ensure!(
        state.detached() && !state.timer_active,
        "USB or timer still running"
    );
    let expected: &[u32] = match fault {
        Fault::None => &EXPECTED_MS,
        Fault::Timer => &[602, 602],
        _ => &[],
    };
    ensure!(
        state.edges == expected,
        "Unexpected RF 07 transitions {:?}",
        state.edges
    );
    Ok(state.edges.clone())
}

pub fn check_port_pulse(image: &ApplicationImage) -> Result<Value> {
    let vectors = inspect_vectors(PROBE, image.bytes())?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.end <= FLASH_PAGES.end
            && vectors.stack == SRAM.end
            && ENTRY_RECORD == SRAM.start + 4,
        "RF 07 layout"
    );
    let mut runs = 0;
    let mut edges = Vec::new();
    for warm in [false, true] {
        for control in [0, 2] {
            for mask in [0, 1] {
                edges = run(vectors.reset, warm, control, mask, Fault::None)?;
                runs += 1;
            }
        }
    }
    for fault in [Fault::CoreClock, Fault::UsbClock, Fault::Timer] {
        run(vectors.reset, true, 2, 1, fault)?;
    }
    let events: Vec<_> = edges
        .iter()
        .enumerate()
        .map(|(i, t)| {
            json!({
                "event":"port","time":t*1000,"connected":i%2==0,"changed":true
            })
        })
        .collect();
    Ok(json!({"version":"0.0.7","image_bytes":PROBE.len(),
        "payload_sha256":format!("{:x}",Sha256::digest(PROBE)),
        "successful_runs":runs,"entry_before_mmio":true,"ends_detached":true,
        "faults_checked":["core_clock","usb_clock","timer_stall_on_first_pulse"],
        "source":"unicorn","timing":"modeled_systick_us","events":events,
        "loader_present":false,"physical_marker_verified":false,"application_entered":null,"flash_ready":false}))
}

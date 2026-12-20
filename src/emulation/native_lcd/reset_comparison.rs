//! Compare the preserved trial with the reference. No physical device or loader.
use super::*;
use RegisterARM::*;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

#[derive(Default, serde::Serialize)]
pub(super) struct Attachment {
    masked_at_pullup: Option<bool>,
    spi_bytes_after_pullup: usize,
    masked_spi_bytes_after_pullup: usize,
}

pub(super) fn observe(cpu: &mut Cpu<'static>) -> Result<()> {
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        0x4000_5c58,
        0x4000_5c58,
        |cpu, _, _, _, v| {
            if v & 0x8000 != 0 {
                let masked = cpu.reg_read(PRIMASK).unwrap() != 0;
                cpu.get_data_mut().attachment.masked_at_pullup = Some(masked);
            }
            true
        },
    )?;
    cpu.add_mem_hook(HookType::MEM_WRITE, DATA, DATA, |cpu, _, _, n, _| {
        if cpu.get_data().attachment.masked_at_pullup.is_some() {
            let masked = cpu.reg_read(PRIMASK).unwrap() != 0;
            let a = &mut cpu.get_data_mut().attachment;
            a.spi_bytes_after_pullup += n;
            if masked {
                a.masked_spi_bytes_after_pullup += n;
            }
        }
        true
    })?;
    Ok(())
}

// Isolate reset before either runtime can modify the C/Rust globals.
// No peripheral, interrupt, ROM or loader emulation is installed at this stage.
fn replay(bytes: &[u8], spec: &Value, control: u64, primask: u64, fill: u8) -> Result<Value> {
    let field = |name: &str| spec[name].as_u64().context("Missing Ghidra field");
    let mut cpu = Unicorn::new(Arch::ARM, Mode::MCLASS | Mode::THUMB)?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    cpu.mem_map(
        FLASH_PAGES.start,
        FLASH_PAGES.end - FLASH_PAGES.start,
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, bytes)?;
    let ram_len = SRAM.end - SRAM.start;
    cpu.mem_map(SRAM.start, ram_len, Prot::READ | Prot::WRITE)?;
    cpu.mem_map(0xe000_e000, 4096, Prot::READ | Prot::WRITE)?;
    let mut expected = vec![fill; ram_len as usize];
    cpu.mem_write(SRAM.start, &expected)?;
    cpu.reg_write(MSP, SRAM.end - 256)?;
    cpu.reg_write(PSP, SRAM.end - 512)?;
    cpu.reg_write(CONTROL, control)?;
    cpu.reg_write(PRIMASK, primask)?;
    let vector = u32::from_le_bytes(bytes[4..8].try_into()?) as u64;
    ensure!(
        vector == field("reset_vector")? && vector & 1 == 1,
        "Unexpected reset vector"
    );
    let checkpoint = field("checkpoint")?;
    cpu.emu_start(vector, checkpoint, 2_000_000, 300_000)?;
    ensure!(cpu.reg_read(PC)? == checkpoint, "Runtime entry not reached");
    let vtor = u32::from_le_bytes(
        cpu.mem_read_as_vec(VECTOR_TABLE_REGISTER, 4)?
            .try_into()
            .unwrap(),
    );
    ensure!(
        vtor as u64 == APPLICATION_START && field("vtor")? == APPLICATION_START,
        "VTOR mismatch"
    );
    let range = |name: &str| -> Result<usize> {
        let address = field(name)?;
        ensure!((SRAM.start + 4..=SRAM.end).contains(&address), "RAM extent");
        Ok((address - SRAM.start) as usize)
    };
    let (start, end) = (range("data_start")?, range("data_end")?);
    let (zero, limit) = (range("bss_start")?, range("bss_end")?);
    ensure!(
        start < end && end <= zero && zero < limit,
        "Invalid section order"
    );
    let data = field("data_load")?
        .checked_sub(APPLICATION_START)
        .context("data source")? as usize;
    ensure!(
        data + (end - start) == bytes.len(),
        "Initializer is not the application tail"
    );
    expected[start..end].copy_from_slice(&bytes[data..]);
    expected[zero..limit].fill(0);
    ensure!(
        cpu.mem_read_as_vec(SRAM.start, expected.len())? == expected,
        "Unexpected RAM contents"
    );
    ensure!(
        cpu.reg_read(SP)? == SRAM.end && field("stack")? == SRAM.end,
        "Stack mismatch"
    );
    Ok(json!({"data_bytes":end-start,"zero_bytes":limit-zero,
        "sp":cpu.reg_read(SP)?,"control":cpu.reg_read(CONTROL)?,"primask":cpu.reg_read(PRIMASK)?,
        "first_word_preserved":true,"all_ram_verified":true,"vtor":vtor}))
}

fn during_frame(
    reference: &[u8],
    control: u64,
    fill: u8,
    target: usize,
    expected: &Bus,
) -> Result<Value> {
    let (mut cpu, reset) = prepare_boot(
        IMAGE,
        reference,
        fill,
        control,
        Fault::None,
        bank_probe::DEFAULT,
        ClockProfile::default(),
    )?;
    cpu.add_block_hook(
        APPLICATION_START,
        APPLICATION_START + IMAGE.len() as u64 - 1,
        move |cpu, _, _| {
            let s = cpu.get_data();
            if !s.pause_foreground && s.irqs == 0 && s.attachment.spi_bytes_after_pullup >= target {
                let _ = cpu.emu_stop();
            }
        },
    )?;
    cpu.emu_start(reset, PARK, 2_000_000, 1_500_000)?;
    let at = cpu.get_data().attachment.spi_bytes_after_pullup;
    let pc = cpu.reg_read(PC)?;
    ensure!(
        (target..1048).contains(&at) && pc != PARK,
        "Did not interrupt redraw"
    );
    ensure!(cpu.reg_read(PRIMASK)? == 0, "USB still masked");
    cpu.get_data_mut().pause_foreground = true;
    usb::reset(&mut cpu)?;
    let reply =
        usb::transact(&mut cpu, [128, 6, 0, 1, 0, 0, 8, 0], 8)?.context("No device descriptor")?;
    ensure!(
        reply == [18, 1, 0, 2, 0, 0, 0, 64]
            && cpu.reg_read(PC)? == pc
            && cpu.get_data().attachment.spi_bytes_after_pullup == at,
        "Control transfer interrupted foreground"
    );
    cpu.get_data_mut().pause_foreground = false;
    interrupt::resume(&mut cpu)?;
    cpu.get_data().bus.finish()?;
    ensure!(
        cpu.get_data().bus.transfers == expected.transfers,
        "USB altered display bytes"
    );
    usb::enumerate(&mut cpu)?;
    Ok(
        json!({"after_spi_bytes":at,"short_descriptor":reply,"lcd_trace_unchanged":true,
        "enumerated_after_second_reset":true}),
    )
}

fn stock_handoff(reference: &ApplicationImage, control: u64) -> Result<Value> {
    use crate::emulation::{cortex_m::*, peripheral_registers};
    use crate::firmware::routines::START_SCHEDULER;
    use std::{cell::RefCell, rc::Rc};
    let mut cpu = create_processor(reference)?;
    peripheral_registers::install(&mut cpu)?;
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    cpu.add_mem_hook(
        HookType::MEM_WRITE,
        0x4000_5c58,
        0x4000_5c58,
        move |cpu, _, _, _, v| {
            if v & 0x8000 != 0 {
                sink.borrow_mut()
                    .push(json!({"pc":cpu.reg_read(PC).unwrap(),
                "primask":cpu.reg_read(PRIMASK).unwrap()}));
            }
            true
        },
    )?;
    let ram_word = Rc::new(RefCell::new([0usize; 2]));
    let counts = ram_word.clone();
    cpu.add_mem_hook(
        HookType::MEM_WRITE | HookType::MEM_READ,
        SRAM.start,
        SRAM.start + 3,
        move |_, kind, _, _, _| {
            counts.borrow_mut()[usize::from(kind == MemType::WRITE)] += 1;
            true
        },
    )?;
    cpu.mem_write(SRAM.start, &[0xa5; 4])?;
    cpu.reg_write(MSP, SRAM.end - 256)?;
    cpu.reg_write(PSP, SRAM.end - 512)?;
    cpu.reg_write(CONTROL, control)?;
    cpu.reg_write(PRIMASK, u64::from(control == 2))?;
    run_until(&mut cpu, reference.reset_vector(), START_SCHEDULER.address)?;
    let trace = &cpu.get_data().trace.register_accesses;
    let accesses = |address: &str| trace.get(address).map_or(0, |r| r.writes);
    Ok(
        json!({"pullup":events.borrow().clone(),"reserved_ram_word_reads_writes":*ram_word.borrow(),
        "systick_reload":read_word(&cpu,0xe000_e014)?,
        "watchdog_control_writes":[accesses("0x40002C00"),accesses("0x40003000")],
        "usb_mux_writes":accesses("0x40021058"),
        "scope":"Through scheduler entry with synthetic ready bits and lab peripheral hooks"}),
    )
}

#[test]
#[ignore = "Needs the three local Ghidra inputs and the private display profile"]
fn compare_preserved_reset() -> Result<()> {
    ensure!(
        option_env!("RF_BANK_DISPLAY") == Some("1") && cfg!(feature = "private-usb-test"),
        "Display profile required"
    );
    let root = Path::new("out/ghidra/arm-reset");
    let load = |name: &str| -> Result<Value> {
        Ok(serde_json::from_slice(&fs::read(
            root.join(format!("{name}-startup.json")),
        )?)?)
    };
    let (stock, trial) = (load("stock")?, load("trial")?);
    let candidate = load("candidate")?;
    ensure!(
        format!("{:x}", Sha256::digest(IMAGE))
            == "f98cc76b15a0cd54181666bc29433146ef4228ff46ec858ebf80ac07fae08cba",
        "Candidate differs from the reviewed build"
    );
    let reference = ApplicationImage::open(Path::new(crate::firmware::DEFAULT_PACKAGE))?;
    let old = fs::read("out/bank-display/probe.bin")?;
    ensure!(
        format!("{:x}", Sha256::digest(&old))
            == "ffb96e047eaa96f90c2f76c5191081b243a1bddad20f585782a45ece41c67b96",
        "The trial image changed"
    );
    let old_idle = 0x0800_7b26;
    let offset = (old_idle - APPLICATION_START) as usize;
    ensure!(
        &old[offset..offset + 2] == [0x20, 0xbf],
        "Expected archived WFE"
    );
    let mut rows = Vec::new();
    for control in [0, 2] {
        for mask in [0, 1] {
            for fill in [0x5a, 0xa5] {
                let a = replay(reference.bytes(), &stock, control, mask, fill)?;
                let b = replay(&old, &trial, control, mask, fill)?;
                let c = replay(IMAGE, &candidate, control, mask, fill)?;
                ensure!(b == c, "Reset outcome changed between diagnostic builds");
                ensure!(
                    a["control"] == control && a["primask"] == mask,
                    "Unexpected stock handoff"
                );
                ensure!(
                    b["control"] == 0 && b["primask"] == 1,
                    "Unexpected trial handoff"
                );
                rows.push(json!({"entry_control":control,"entry_primask":mask,"fill":fill,"stock":a,"trial":b,"candidate":c}));
            }
        }
    }
    let mut attach = Vec::new();
    for (control, fill) in [(0, 0x5a), (2, 0xa5)] {
        let previous = boot_to_idle(
            (&old, old_idle),
            reference.bytes(),
            fill,
            control,
            Fault::None,
            bank_probe::DEFAULT,
            ClockProfile::default(),
        )?;
        let mut current = boot(reference.bytes(), fill, control, Fault::None)?;
        let before = &previous.get_data().attachment;
        let after = &current.get_data().attachment;
        ensure!(
            before.masked_at_pullup == Some(true) && before.masked_spi_bytes_after_pullup == 1048,
            "Unexpected historical LCD timing"
        );
        ensure!(
            after.masked_at_pullup == Some(false)
                && after.masked_spi_bytes_after_pullup == 0
                && after.spi_bytes_after_pullup == 1048,
            "USB blocked during bank display"
        );
        let interruptions = [1, 524, 1047]
            .map(|n| during_frame(reference.bytes(), control, fill, n, &current.get_data().bus))
            .into_iter()
            .collect::<Result<Vec<_>>>()?;
        attach.push(
            json!({"control":control,"stock":stock_handoff(&reference,control)?,
            "trial":before,"candidate":after,"interruptions":interruptions}),
        );
        usb::enumerate(&mut current)?;
    }
    let result = json!({"scope":"Unicorn from application reset. No physical handoff or loader.",
        "reset_cases":rows,"attachments":attach,"candidate_sha256":format!("{:x}",Sha256::digest(IMAGE)),
        "physical_cause_known":false,"flash_ready":false});
    println!("{}", result["attachments"]);
    fs::write(
        root.join("comparison.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    Ok(())
}

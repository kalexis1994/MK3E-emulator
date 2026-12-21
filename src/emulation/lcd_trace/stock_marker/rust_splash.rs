//! Observe the linked ARM renderer without substituting host code for it.
use super::*;
use crate::emulation::cortex_m::read_word;
use anyhow::Context;

#[path = "../../../../rust-splash/src/band.rs"]
mod band;

fn exercise(
    image: &ApplicationImage,
    stock: &Replay,
    initial_tick: u32,
) -> Result<(Framebuffer, Value)> {
    let mut cpu = boot_on(create_processor(image)?, image, false)?;
    prepare(&mut cpu, false)?;
    if initial_tick != 0 {
        cpu.mem_write(TICK_COUNTER, &initial_tick.to_le_bytes())?;
    }
    let extension = INITIAL_DATA_SOURCE + (INITIALIZED_DATA.end - INITIALIZED_DATA.start);
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    cpu.add_code_hook(APPLICATION_START, FLASH_PAGES.end - 1, move |cpu, pc, _| {
        if cpu
            .get_data()
            .lcd
            .as_ref()
            .is_some_and(|trace| trace.attachment.is_none())
        {
            log.borrow_mut().push(pc as u32);
        }
    })?;
    let observation = Rc::new(RefCell::new(None));
    let entry = observation.clone();
    cpu.add_code_hook(extension, extension, move |cpu, _, _| {
        let result = (|| -> Result<()> {
            ensure!(
                entry.borrow().is_none(),
                "Startup renderer called more than once"
            );
            ensure!(
                cpu.reg_read(RegisterARM::R1)? == STARTUP_BUFFER as u64
                    && cpu.reg_read(RegisterARM::R0)? == 0x2000_2130,
                "Unexpected display arguments"
            );
            ensure!(
                cpu.mem_read_as_vec(STARTUP_BUFFER.into(), WIDTH)? == [255; WIDTH],
                "Nonblank band"
            );
            *entry.borrow_mut() = Some((
                read_word(cpu, TICK_COUNTER)?,
                cpu.reg_read(RegisterARM::SP)?,
            ));
            Ok(())
        })();
        stop_on_error(cpu, result);
    })?;
    let restored = Rc::new(RefCell::new(false));
    let exit = restored.clone();
    let sample = observation.clone();
    cpu.add_code_hook(0x0800_96dc, 0x0800_96dc, move |cpu, _, _| {
        let result = (|| -> Result<()> {
            let (_, stack) = sample.borrow().context("No renderer entry")?;
            ensure!(
                cpu.reg_read(RegisterARM::SP)? == stack,
                "Stack not balanced"
            );
            ensure!(
                cpu.mem_read_as_vec(STARTUP_BUFFER.into(), WIDTH)? == [255; WIDTH],
                "Page not restored"
            );
            *exit.borrow_mut() = true;
            Ok(())
        })();
        stop_on_error(cpu, result);
    })?;
    let trace = finish(cpu, MAIN.address, false)?;
    let (tick, _) = observation.take().context("No tick sample")?;
    ensure!(
        *restored.borrow(),
        "Missing return to original display setup"
    );
    let frame = startup_frame(&trace.bus.transfers)?;
    let mut expected = [255; WIDTH];
    band::render(&mut expected, tick as u16);
    ensure!(
        frame.bytes()[..WIDTH] == expected
            && frame.bytes()[WIDTH..] == stock.frame.bytes()[WIDTH..],
        "Displayed page differs from the Rust rendering"
    );
    let path = calls.take();
    let start = stock
        .path
        .iter()
        .position(|pc| *pc == MAIN.address as u32)
        .context("Missing main")?;
    let unchanged = path.iter().filter(|pc| u64::from(**pc) < extension);
    ensure!(
        unchanged.eq(stock.path[start..].iter()),
        "Changed stock control flow"
    );
    let count = path.len() - (stock.path.len() - start);
    ensure!(
        (1..10_000).contains(&count),
        "Unexpected Rust instruction count"
    );
    // The reviewed ARM prologue saves five words and reserves 44 more bytes.
    // Only the source of the presenter's stack-local LCD commands
    // moves. Compare every command and every pixel transfer on the wire.
    let mut events = trace.events.clone();
    let mut relocated_commands = 0;
    for (original, actual) in stock.trace.events.iter().zip(&mut events) {
        if original["kind"] == "send"
            && matches!(original["bytes"].as_u64(), Some(1 | 2))
            && original["source"] == "20023FAC"
            && actual["source"] == "20023F6C"
        {
            actual["source"] = original["source"].clone();
            relocated_commands += 1;
        }
    }
    ensure!(
        relocated_commands == 16,
        "Expected two stack-local commands per LCD page"
    );
    let changed = compare_events(&stock.trace.events, &events)?;
    Ok((
        frame,
        json!({"tick":tick,"displayed_hex":format!("{:04X}",tick as u16),
        "rust_instruction_entries":count,"changed_display_bytes":changed,
        "relocated_stack_commands":relocated_commands,
        "returned_to_original":true,"page_and_stack_restored":true,"usb_attachment":trace.attachment}),
    ))
}

pub(crate) fn verify_rust_display(
    original: &ApplicationImage,
    image: &ApplicationImage,
) -> Result<(Framebuffer, Value)> {
    let baseline = replay(original, None)?;
    let (frame, first) = exercise(image, &baseline, 0)?;
    let (alternate, second) = exercise(image, &baseline, 0x9a7b)?;
    ensure!(frame.bytes() != alternate.bytes(), "Tick change invisible");
    Ok((
        frame,
        json!({"startup":first,"alternate_counter":second,"stock_logo_bytes_unchanged":true}),
    ))
}

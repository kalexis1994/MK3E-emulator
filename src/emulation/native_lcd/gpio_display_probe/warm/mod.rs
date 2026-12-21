//! An optical marker for the specific case of a still-active LCD at entry.
use super::*;
use crate::emulation::lcd_trace::warm_panel;
mod machine;
mod optical;
use machine::{Registers, Run, run};

include!(concat!(env!("OUT_DIR"), "/warm-display-probe.rs"));
const IMAGE_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/warm-display-probe.bin"));

fn decode(run: &Run) -> Result<&[u8]> {
    let [
        PanelTransfer::Command(page),
        PanelTransfer::Command(column),
        PanelTransfer::Data(bytes),
    ] = run.pins.bus.transfers.as_slice()
    else {
        bail!("Missing complete marker transfers")
    };
    ensure!(
        page == &[0xb0] && column == &[0x10, 4] && bytes.len() == 128 && run.pins.edges == 1048,
        "Unexpected LCD address or length"
    );
    Ok(bytes)
}

pub fn check_warm_display(image: &ApplicationImage) -> Result<(Framebuffer, Value)> {
    let vectors = inspect_vectors(IMAGE_BYTES, image.bytes())?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.stack == SRAM.end
            && vectors.end <= FLASH_PAGES.end,
        "Marker layout"
    );
    let reset = vectors.reset;
    let fixture = warm_panel(image)?;
    let regs = Registers {
        clock: fixture.clock,
        modes: fixture.modes,
        output_type: fixture.output_type,
        levels: fixture.levels,
    };
    let mut runs = Vec::new();
    let baseline = &fixture.frame.bytes()[..128];
    let mut landmarks = None;
    let mut preview = [0u8; 1024];
    preview.copy_from_slice(fixture.frame.bytes());
    for control in [0, 2] {
        for mask in [0, 1] {
            let mut prior = None;
            for fill in [0xa5, 0x5a] {
                let replay = run(reset, &regs, mask, control, fill, None)?;
                ensure!(
                    replay.status == Some(0),
                    "Stock GPIO fixture refused, modes {:08x}, levels {:08x}",
                    regs.modes,
                    regs.levels
                );
                let marker = decode(&replay)?;
                ensure!(
                    optical::transition(baseline, marker)
                        == Some(optical::Sample {
                            primask: mask,
                            control
                        }),
                    "Incoming register sample mismatch"
                );
                landmarks.get_or_insert(replay.steps);
                ensure!(
                    marker == prior.get_or_insert_with(|| marker.to_vec()),
                    "Stack fill changed stripe"
                );
                if mask == 0 && control == 0 {
                    preview[..128].copy_from_slice(marker);
                }
                runs.push(
                    json!({"primask":mask,"control":control,"stack_fill":fill,"steps":replay.steps,
                    "page_sha256":format!("{:x}",Sha256::digest(marker))}),
                );
            }
        }
    }
    let quiet = inactive_bus_controls(reset, &regs)?;
    let interrupted = interruption_controls(reset, &regs, landmarks.context("Missing sample")?)?;
    let evidence = optical::controls(baseline, &preview[..128])?;
    Ok((
        Framebuffer::from_pages(preview),
        json!({
            "source":"stock_application_gpio_fixture","physical_bootloader_state_known":false,
            "loader_present":false,"flash_ready":false,"physical_application_entry":null,
            "physical_visibility_verified":false,"usb_mapped":false,
            "payload_sha256":format!("{:x}",Sha256::digest(IMAGE_BYTES)),
            "gpio_modes":format!("{:08X}",regs.modes),"gpio_levels":format!("{:08X}",regs.levels),
            "sampling_edges":1048,"display_bytes":131,"runs":runs,"quiet_controls":quiet,
            "optical_controls":evidence,"interrupted":interrupted,"preview":{"primask":0,"control":0,"page":0}
        }),
    ))
}

fn inactive_bus_controls(reset: u64, regs: &Registers) -> Result<Vec<&'static str>> {
    let mut quiet = Vec::new();
    for (name, state) in [
        (
            "gpio_clock_off",
            Registers {
                clock: regs.clock & !2,
                ..*regs
            },
        ),
        (
            "reset_asserted",
            Registers {
                levels: regs.levels & !RESET,
                ..*regs
            },
        ),
        (
            "display_selected",
            Registers {
                levels: regs.levels & !CS,
                ..*regs
            },
        ),
        ("different_modes", Registers { modes: 0, ..*regs }),
        (
            "open_drain",
            Registers {
                output_type: regs.output_type | CS,
                ..*regs
            },
        ),
    ] {
        let replay = run(reset, &state, 1, 2, 0x5a, None)?;
        ensure!(
            replay.status == Some(1)
                && replay.steps.register_writes == 0
                && replay.pins.edges == 0
                && replay.pins.bus.transfers.is_empty(),
            "Unexpected signal for {name}"
        );
        quiet.push(name);
    }
    Ok(quiet)
}

fn interruption_controls(
    reset: u64,
    regs: &Registers,
    sample: machine::Steps,
) -> Result<Vec<Value>> {
    let mut interrupted = Vec::new();
    for (key, step) in [
        ("first_command", sample.first_command),
        ("first_data", sample.first_data),
        ("first_half", sample.first_half),
        ("last_byte", sample.last_byte),
        ("complete_page", sample.complete_page),
    ] {
        let boundary = step.context("Missing marker landmark")?;
        let replay = run(reset, regs, 0, 0, 0xa5, Some(boundary - 1))?;
        ensure!(decode(&replay).is_err(), "Interrupted marker accepted");
        interrupted.push(
            json!({"before":key,"instructions":boundary-1,"sampling_edges":replay.pins.edges}),
        );
    }
    Ok(interrupted)
}

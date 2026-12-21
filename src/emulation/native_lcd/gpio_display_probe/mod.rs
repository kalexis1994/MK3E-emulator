//! Execute the diagnostic from reset without mapping the SPI, DMA or USB blocks.
use super::*;
use sha2::{Digest, Sha256};
mod pins;
mod warm;
use pins::Pins;
pub use warm::check_warm_display;

include!(concat!(env!("OUT_DIR"), "/gpio-display-probe.rs"));
const PROBE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gpio-display-probe.bin"));
const GPIO_CLOCK: u64 = RCC + 0x34;
type Machine<'a> = Unicorn<'a, Pins>;

fn register(
    cpu: &mut Machine<'_>,
    kind: MemType,
    address: u64,
    width: usize,
    value: u32,
    gated: bool,
) -> Result<()> {
    ensure!(width == 4, "Unexpected register width");
    let mask = match address {
        VECTOR_TABLE_REGISTER
            if kind == MemType::WRITE && u64::from(value) == APPLICATION_START =>
        {
            return Ok(());
        }
        0xe000_e010 if kind == MemType::WRITE && value == 0 => return Ok(()),
        GPIO_CLOCK => {
            if gated && kind == MemType::READ {
                cpu.mem_write(address, &[0; 4])?;
            }
            2
        }
        SET if kind == MemType::WRITE && !gated => return cpu.get_data_mut().drive(value),
        GPIO | 0x5000_0408 | 0x5000_040c if !gated => 0xffc0,
        0x5000_0404 if !gated => 0xf8,
        _ => bail!("Unexpected register at {address:#x}"),
    };
    if kind == MemType::WRITE {
        let mut bytes = [0; 4];
        cpu.mem_read(address, &mut bytes)?;
        ensure!(
            (u32::from_le_bytes(bytes) ^ value) & !mask == 0,
            "Changed unrelated bits at {address:#x}"
        );
        if address == GPIO {
            ensure!(value & mask == 0x5540, "Incorrect GPIO mode");
        }
    }
    Ok(())
}

fn execute(
    reset: u64,
    fill: u8,
    control: u64,
    mask: u64,
    gated: bool,
) -> Result<Option<Framebuffer>> {
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, Pins::default())?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    let base = FLASH_PAGES.start;
    cpu.mem_map(
        base,
        (APPLICATION_START - base + PROBE.len() as u64).next_multiple_of(4096),
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, PROBE)?;
    let rw = Prot::READ | Prot::WRITE;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, rw)?;
    cpu.mem_write(SRAM.start, &vec![fill; (SRAM.end - SRAM.start) as usize])?;
    for page in [0xe000_e000, RCC, 0x5000_0000] {
        cpu.mem_map(page, 4096, rw)?;
        cpu.add_mem_hook(
            HookType::MEM_READ | HookType::MEM_WRITE,
            page,
            page + 4095,
            move |cpu, kind, address, width, value| {
                if let Err(error) = register(cpu, kind, address, width, value as u32, gated) {
                    cpu.get_data_mut().error = Some(error.to_string());
                    let _ = cpu.emu_stop();
                }
                true
            },
        )?;
    }
    cpu.mem_write(GPIO, &[fill; 16])?;
    cpu.mem_write(GPIO_CLOCK, &[0xa0; 4])?;
    cpu.reg_write(RegisterARM::MSP, SRAM.end - 256)?;
    cpu.reg_write(RegisterARM::PSP, SRAM.end - 512)?;
    cpu.reg_write(RegisterARM::CONTROL, control)?;
    cpu.reg_write(RegisterARM::PRIMASK, mask)?;
    let result = cpu.emu_start(reset | 1, GPIO_STOP, 5_000_000, 3_000_000);
    if let Some(error) = cpu.get_data_mut().error.take() {
        bail!("{error}")
    }
    result.with_context(|| {
        format!(
            "Guest PC {:#x}",
            cpu.reg_read(RegisterARM::PC).unwrap_or_default()
        )
    })?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == GPIO_STOP
            && cpu.reg_read(RegisterARM::R0)? == u64::from(gated),
        "Unexpected guest stop at {:#x}",
        cpu.reg_read(RegisterARM::PC)?
    );
    ensure!(
        cpu.reg_read(RegisterARM::CONTROL)? == 0
            && cpu.reg_read(RegisterARM::PRIMASK)? == 1
            && cpu.mem_read_as_vec(SRAM.start, 4)? == [fill; 4]
            && cpu.mem_read_as_vec(VECTOR_TABLE_REGISTER, 4)?
                == (APPLICATION_START as u32).to_le_bytes(),
        "Reset state mismatch"
    );
    let pins = cpu.get_data();
    if gated {
        ensure!(
            pins.edges == 0 && pins.bus.transfers.is_empty(),
            "Display activity with no GPIO clock"
        );
        return Ok(None);
    }
    ensure!(
        pins.edges == 2107 * 8,
        "Wrong sampling edge count: {}",
        pins.edges
    );
    Ok(Some(frame(&pins.bus)?))
}

pub fn check_gpio_display(image: &ApplicationImage) -> Result<(Framebuffer, Value)> {
    let vectors = inspect_vectors(PROBE, image.bytes())?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.stack == SRAM.end
            && vectors.end <= FLASH_PAGES.end,
        "Invalid probe layout"
    );
    let mut reference = None;
    let mut runs = 0;
    for fill in [0xa5, 0x5a] {
        for control in [0, 2] {
            for mask in [0, 1] {
                let screen =
                    execute(vectors.reset, fill, control, mask, false)?.context("No frame")?;
                ensure!(
                    screen == *reference.get_or_insert_with(|| screen.clone()),
                    "Non-repeatable frame"
                );
                runs += 1;
            }
        }
    }
    execute(vectors.reset, 0x5a, 2, 0, true)?;
    let screen = reference.context("No successful reset")?;
    let report = json!({
        "version":"0.0.4","payload_sha256":format!("{:x}",Sha256::digest(PROBE)),
        "image_bytes":PROBE.len(),"successful_runs":runs,"sampling_edges":2107*8,
        "screen_sha256":format!("{:x}",Sha256::digest(screen.bytes())),
        "gpio_clock_failure":"stopped before pin setup",
        "physical_timing_verified":false,"physical_handoff_confirmed":false,"flash_ready":false
    });
    Ok((screen, report))
}

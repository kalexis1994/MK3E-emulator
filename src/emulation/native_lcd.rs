//! Trace the independent LCD from reset with no stock code hooks, SVC or mailbox.
mod boot_diagnostics;
pub use boot_diagnostics::diagnose_boot;
mod usb_entry_probe;
pub use usb_entry_probe::check_usb_entry;
mod gpio_display_probe;
pub use gpio_display_probe::{check_gpio_display, check_warm_display};
mod entry_probe;
pub use entry_probe::check_entry_signal;
mod interrupt;
mod led_bus;
mod pixel_dma;
mod music;
mod rehearsal;
#[cfg(test)]
mod reset_comparison;
pub use rehearsal::rehearse_install;
#[cfg(test)]
mod small_midi;
mod stream;
mod usb;
use super::{CustomFirmware, lcd_bus::*};
use crate::{
    display::{Framebuffer, PanelTransfer, decode_frame},
    firmware::{ApplicationImage, memory_layout::*, package_audit::startup::inspect_vectors},
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
pub use stream::NativeTerminal;
use unicorn_engine::{Arch, ArmCpuModel, HookType, MemType, Mode, Prot, RegisterARM, Unicorn};

include!(concat!(env!("OUT_DIR"), "/native-firmware.rs"));
const IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/native-firmware.bin"));
const RCC: u64 = 0x4002_1000;
const REQUEST: [u8; 8] = [0xc0, 0x51, 0, 0, 0, 0, 16, 0];
const CONFIG: [u8; 8] = [0xc0, 0x52, 0, 0, 0, 0, 16, 0];
const BANKS: [u8; 8] = [0xc0, 0x53, 0, 0, 0, 0, 16, 0];
mod bank_probe;
pub use bank_probe::local_bank_previews;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Fault {
    #[default]
    None,
    Clock,
    UsbClock,
    LedDma,
    Transmit,
    Receive,
    Busy,
}

#[derive(Default)]
struct ClockWaits {
    hsi16: u16,
    switch: u16,
    hsi48: u16,
}

// Synthetic delays count register reads, not CPU cycles or microseconds.
fn ready(remaining: &mut u16) -> bool {
    if *remaining == 0 {
        return true;
    }
    *remaining -= 1;
    false
}

#[derive(Default)]
struct State {
    #[cfg(test)]
    attachment: reset_comparison::Attachment,
    #[cfg(test)]
    adc: small_midi::performance::Adc,
    #[cfg(test)]
    row_clock: small_midi::performance::RowClock,
    #[cfg(test)]
    pause_foreground: bool,
    polling_entry: bool,
    usb_timeout_expected: bool,
    waits: ClockWaits,
    exception: Option<u32>,
    irqs: u64,
    ep1: u32,
    ep2: u32,
    usb_start: Vec<(u64, u32, u64)>,
    phy_nops: usize,
    contacts: [u16; 16],
    contact_row: Option<usize>,
    scans: u64,
    lcd_dma: pixel_dma::Engine,
    led_frames: u64,
    led_colors: Option<[super::Rgb; 36]>,
    bus: Bus,
    fault: Fault,
    receive: bool,
    buttons_low: [u32; 2],
    matrix_columns: [u8; 5],
    phase: u32,
    auxiliary_phases: [u32; 9],
    error: Option<String>,
}
type Cpu<'a> = Unicorn<'a, State>;

fn word(cpu: &Cpu<'_>, address: u64) -> Result<u32> {
    let mut data = [0; 4];
    cpu.mem_read(address, &mut data)?;
    Ok(u32::from_le_bytes(data))
}

fn check_configuration(cpu: &Cpu<'_>) -> Result<()> {
    ensure!(
        word(cpu, RCC + 0x34)? & 2 != 0 && word(cpu, RCC + 0x40)? & 0x1000 != 0,
        "Missing peripheral clock"
    );
    ensure!(word(cpu, RCC + 0x30)? & 0x1000 == 0, "SPI in reset");
    ensure!(
        word(cpu, GPIO)? & 0xffc0 == 0x5980 && word(cpu, GPIO + 0x20)? & 0x00f0_f000 == 0,
        "Unexpected GPIO configuration"
    );
    ensure!(
        word(cpu, SPI)? == 0x347 && word(cpu, SPI + 4)? == 0x1700,
        "Unexpected SPI configuration"
    );
    Ok(())
}

fn access(cpu: &mut Cpu<'_>, kind: MemType, address: u64, width: usize, value: u32) -> Result<()> {
    let fault = cpu.get_data().fault;
    if option_env!("RF_SMALL_MIDI") == Some("dma")
        && pixel_dma::access(cpu, kind, address, width, value)?
    {
        return Ok(());
    }
    if kind == MemType::READ {
        match address {
            0x5000_0c10
                if option_env!("RF_SMALL_MIDI") == Some("surface")
                    || (matches!(
                        option_env!("RF_SMALL_MIDI"),
                        Some(
                            "performance" | "velocity" | "controls" | "refresh" | "stream" | "dma"
                        )
                    ) && cpu.get_data().contact_row.is_none()) =>
            {
                ensure!(
                    width == 4
                        && cpu.reg_read(RegisterARM::IPSR)? == 15
                        && word(cpu, 0x5000_0c0c)? & (3 << 18) == 1 << 18,
                    "Invalid PD9 sample"
                );
            }
            0x5000_0c10 => {
                ensure!(
                    width == 4 && cpu.reg_read(RegisterARM::IPSR)? == 15,
                    "Invalid contact read"
                );
                let s = cpu.get_data_mut();
                let row = s
                    .contact_row
                    .take()
                    .context("PD sampled without a selector write")?;
                let levels = !u32::from(s.contacts[row]);
                #[cfg(test)]
                let levels = if s.row_clock.residual() {
                    levels & !u32::from(s.contacts[(row + 15) % 16])
                } else {
                    levels
                };
                s.scans += 1;
                cpu.mem_write(address, &levels.to_le_bytes())?;
            }
            RCC => {
                let mut control = word(cpu, RCC)? & !0x0080_0400;
                if fault != Fault::Clock
                    && control & 0x100 != 0
                    && ready(&mut cpu.get_data_mut().waits.hsi16)
                {
                    control |= 0x400;
                }
                if fault != Fault::UsbClock
                    && control & (1 << 22) != 0
                    && ready(&mut cpu.get_data_mut().waits.hsi48)
                {
                    control |= 1 << 23;
                }
                cpu.mem_write(RCC, &control.to_le_bytes())?;
            }
            RCC2 => {
                let cfgr = word(cpu, RCC2)?;
                if (cfgr & 0x38) != ((cfgr & 7) << 3) && ready(&mut cpu.get_data_mut().waits.switch)
                {
                    cpu.mem_write(RCC2, &((cfgr & !0x38) | ((cfgr & 7) << 3)).to_le_bytes())?;
                }
            }
            STATUS => {
                let state = cpu.get_data_mut();
                let mut sr = state.bus.status()?;
                if state.receive && sr & 2 != 0 && fault != Fault::Receive {
                    sr |= 1;
                }
                if fault == Fault::Busy {
                    sr |= 128;
                }
                cpu.mem_write(STATUS, &sr.to_le_bytes())?;
            }
            DATA => {
                ensure!(
                    width == 1 && cpu.get_data().receive,
                    "Missing or wide SPI read"
                );
                cpu.get_data_mut().receive = false;
            }
            _ => {}
        }
        return Ok(());
    }
    match address {
        0x4002_102c => {
            ensure!(width == 4, "Bad USB reset register width");
            usb::peripheral_reset(cpu, value)?;
        }
        0x5000_0818 | 0x5000_0828
            if matches!(
                option_env!("RF_SMALL_MIDI"),
                Some("controls" | "refresh" | "stream" | "dma")
            ) && value & 0xf800 != 0 =>
        {
            ensure!(width == 4 && value & !0xf800 == 0, "Invalid encoder mask");
            let mut pins = 0x780;
            if address == 0x5000_0828 {
                ensure!(value.is_power_of_two(), "Multiple active encoder rows");
                let row = value.trailing_zeros() as usize - 11;
                let state = cpu.get_data();
                let phase = |i: usize| {
                    if i == 0 {
                        state.phase
                    } else {
                        state.auxiliary_phases[i - 1]
                    }
                };
                pins = (phase(row * 2) << 9) | (phase(row * 2 + 1) << 7);
                if row != 0 {
                    ensure!(
                        word(cpu, 0x5000_0800)? & 0xffff_c000 == 0x5540_0000
                            && word(cpu, 0x5000_0804)? & 0xf800 == 0xf800
                            && word(cpu, 0x5000_080c)? & 0xffff_c000 == 0x0015_4000,
                        "Invalid rotary matrix"
                    );
                }
            }
            cpu.mem_write(0x5000_0810, &pins.to_le_bytes())?;
        }
        0x5000_0818 if value != 1 << 11 => {
            let bits = value & 0xffff;
            ensure!(
                width == 4
                    && bits ^ (value >> 16) == 0x2f
                    && bits & (value >> 16) == 0
                    && word(cpu, 0x5000_0800)? & 0xcff == 0x455
                    && word(cpu, RCC_IO)? & 12 == 12
                    && word(cpu, 0x5000_0c00)? & 0x33fff == 0
                    && word(cpu, 0x5000_0c0c)? & 0x33fff == 0x11555,
                "Bad keyboard select configuration"
            );
            let row = [2, 34, 10, 42, 6, 38, 0, 32, 8, 40, 4, 36, 12, 44, 14, 46]
                .iter()
                .position(|&b| b == bits)
                .context("Unknown row")?;
            let state = cpu.get_data_mut();
            ensure!(
                state.contact_row.is_none() && row == (state.scans % 16) as usize,
                "Unexpected matrix scan order"
            );
            state.contact_row = Some(row);
            #[cfg(test)]
            state.row_clock.selected();
        }
        0x5000_0c00 | 0x5000_0c0c | 0x4002_1058 | 0x4002_103c | 0x4002_1038 | 0x5000_0820 => {
            ensure!(width == 4, "Invalid control register width");
        }
        0x4000_0400..=0x4000_0434 | 0x4002_0000..=0x4002_0050 | 0x4002_080c => {
            let idle_slots = if matches!(
                option_env!("RF_SMALL_MIDI"),
                Some(
                    "panel"
                        | "surface"
                        | "performance"
                        | "velocity"
                        | "controls"
                        | "refresh"
                        | "stream"
                        | "dma"
                )
            ) {
                256
            } else {
                0
            };
            led_bus::access(cpu, address, width, value, idle_slots)?;
        }
        SET | CLEAR
            if matches!(
                option_env!("RF_SMALL_MIDI"),
                Some(
                    "surface"
                        | "performance"
                        | "velocity"
                        | "controls"
                        | "refresh"
                        | "stream"
                        | "dma"
                )
            ) && value.is_power_of_two()
                && value & 0xf800 != 0 =>
        {
            let row = value.trailing_zeros() as usize - 11;
            let cols = if address == CLEAR {
                cpu.get_data().matrix_columns[row] as u32
            } else {
                0
            };
            if address == CLEAR {
                ensure!(
                    word(cpu, GPIO)? & 0xffc0_0000 == 0x5540_0000
                        && word(cpu, GPIO + 4)? & 0xf800 == 0xf800,
                    "Invalid switch row configuration"
                );
            }
            let extra = if row == 3 && address == CLEAR {
                cpu.get_data().buttons_low
            } else {
                [0; 2]
            };
            let a = (cols & 3) << 9 | (cols & 4) << 13 | extra[0];
            let b = (cols & 24) << 5 | extra[1];
            let d = (cols & 32) << 4;
            for (port, bits) in [(0x5000_0010, !a), (GPIO + 16, !b), (0x5000_0c10, !d)] {
                cpu.mem_write(port, &bits.to_le_bytes())?;
            }
        }
        SET | CLEAR if value == 1 << 14 => {
            let low = cpu.get_data().buttons_low;
            for (input, mask) in [(0x5000_0010, low[0]), (GPIO + 16, low[1])] {
                let pins = if address == CLEAR { !mask } else { u32::MAX };
                cpu.mem_write(input, &pins.to_le_bytes())?;
            }
        }
        0x5000_0818 | 0x5000_0828 if value == 1 << 11 => {
            let phase = if address == 0x5000_0828 {
                cpu.get_data().phase
            } else {
                3
            };
            cpu.mem_write(0x5000_0810, &(phase << 9).to_le_bytes())?;
        }
        0x5000_0000 | 0x5000_000c | 0x5000_0800 | 0x5000_0804 | 0x5000_080c => {
            ensure!(width == 4, "Wrong input register width")
        }
        RCC | RCC2 | RCC_IO | RCC_RESET | RCC_APB | GPIO | SET | CLEAR | SPI => {
            ensure!(width == 4, "Wrong register width")
        }
        DATA => {
            check_configuration(cpu)?;
            ensure!(!cpu.get_data().receive, "RX overrun");
            cpu.get_data_mut().receive = true;
        }
        a if [GPIO + 4, GPIO + 8, GPIO + 12, GPIO + 0x20, SPI + 4].contains(&a) => {
            ensure!(width == 4, "Wrong register width")
        }
        _ => bail!("Unexpected peripheral write {address:#x}"),
    }
    cpu.get_data_mut().bus.write(address, width, value)
}

const RCC2: u64 = RCC + 8;
const RCC_RESET: u64 = RCC + 0x30;
const RCC_IO: u64 = RCC + 0x34;
const RCC_APB: u64 = RCC + 0x40;

fn boot(reference: &[u8], fill: u8, control: u64, fault: Fault) -> Result<Cpu<'static>> {
    boot_from(IMAGE, reference, fill, control, fault)
}

fn boot_from(
    payload: &[u8],
    reference: &[u8],
    fill: u8,
    control: u64,
    fault: Fault,
) -> Result<Cpu<'static>> {
    boot_profile(
        payload,
        reference,
        fill,
        control,
        fault,
        bank_probe::DEFAULT,
    )
}

fn boot_profile(
    payload: &[u8],
    reference: &[u8],
    fill: u8,
    control: u64,
    fault: Fault,
    banks: bank_probe::Profile,
) -> Result<Cpu<'static>> {
    boot_with_clocks(
        payload,
        reference,
        fill,
        control,
        fault,
        banks,
        ClockProfile::default(),
    )
}

struct ClockProfile {
    usbsel: u32,
    hsi48_running: bool,
    waits: ClockWaits,
}
impl Default for ClockProfile {
    fn default() -> Self {
        Self {
            usbsel: 2,
            hsi48_running: false,
            waits: ClockWaits::default(),
        }
    }
}

fn boot_with_clocks(
    payload: &[u8],
    reference: &[u8],
    fill: u8,
    control: u64,
    fault: Fault,
    banks: bank_probe::Profile,
    clocks: ClockProfile,
) -> Result<Cpu<'static>> {
    boot_to_idle(
        (payload, PARK),
        reference,
        fill,
        control,
        fault,
        banks,
        clocks,
    )
}

fn boot_to_idle(
    (payload, idle): (&[u8], u64),
    reference: &[u8],
    fill: u8,
    control: u64,
    fault: Fault,
    banks: bank_probe::Profile,
    clocks: ClockProfile,
) -> Result<Cpu<'static>> {
    let (mut cpu, reset) = prepare_boot(payload, reference, fill, control, fault, banks, clocks)?;
    cpu.emu_start(reset, idle, 2_000_000, 1_500_000)
        .context("Native reset")?;
    if let Some(error) = cpu.get_data_mut().error.take() {
        bail!("{error}")
    }
    let pc = cpu.reg_read(RegisterARM::PC)?;
    ensure!(pc == idle, "Did not reach idle: PC {pc:#x}");
    interrupt::check_entry(&cpu)?;
    usb::check_handoff(&mut cpu)?;
    ensure!(
        cpu.reg_read(RegisterARM::CONTROL)? == 0 && cpu.reg_read(RegisterARM::PRIMASK)? == 0,
        "Unexpected CPU mode"
    );
    ensure!(
        u64::from(word(&cpu, VECTOR_TABLE_REGISTER)?) == APPLICATION_START,
        "Incorrect VTOR"
    );
    ensure!(
        cpu.mem_read_as_vec(SRAM.start, 4)? == [fill; 4],
        "First RAM word modified"
    );
    Ok(cpu)
}

fn prepare_boot(
    payload: &[u8],
    reference: &[u8],
    fill: u8,
    control: u64,
    fault: Fault,
    banks: bank_probe::Profile,
    clocks: ClockProfile,
) -> Result<(Cpu<'static>, u64)> {
    let vectors = inspect_vectors(payload, reference)?;
    ensure!(
        vectors.incompatible_slots.is_empty()
            && vectors.stack == SRAM.end
            && vectors.end <= FLASH_PAGES.end,
        "Native vector or load bounds mismatch"
    );
    let mut state = State {
        usb_timeout_expected: fault == Fault::UsbClock || clocks.waits.hsi48 >= 8192,
        waits: clocks.waits,
        fault,
        phase: 3,
        ..Default::default()
    };
    state.bus.stalled = fault == Fault::Transmit;
    let mut cpu = Unicorn::new_with_data(Arch::ARM, Mode::MCLASS | Mode::THUMB, state)?;
    cpu.ctl_set_cpu_model(ArmCpuModel::CORTEX_M0 as i32)?;
    cpu.mem_map(
        FLASH_PAGES.start,
        FLASH_PAGES.end - FLASH_PAGES.start,
        Prot::READ | Prot::EXEC,
    )?;
    cpu.mem_write(APPLICATION_START, payload)?;
    let rw = Prot::READ | Prot::WRITE;
    cpu.mem_map(SRAM.start, SRAM.end - SRAM.start, rw)?;
    cpu.mem_write(SRAM.start, &vec![fill; (SRAM.end - SRAM.start) as usize])?;
    cpu.mem_map(0xe000_e000, 4096, rw)?;
    usb::install(&mut cpu)?;
    interrupt::install(&mut cpu, control == 2)?;
    for page in [RCC, GPIO & !0xfff, SPI, 0x4000_0000, 0x4002_0000] {
        cpu.mem_map(page, 4096, rw)?;
        cpu.add_mem_hook(
            HookType::MEM_READ | HookType::MEM_WRITE,
            page,
            page + 4095,
            |cpu, kind, address, width, value| {
                if let Err(error) = access(cpu, kind, address, width, value as u32) {
                    cpu.get_data_mut().error = Some(error.to_string());
                    let _ = cpu.emu_stop();
                }
                true
            },
        )?;
    }
    cpu.mem_write(GPIO, &u32::MAX.to_le_bytes())?;
    bank_probe::seed(&mut cpu, banks)?;
    cpu.mem_write(GPIO + 0x20, &u32::MAX.to_le_bytes())?;
    let cr = 0x1800u32 | if clocks.hsi48_running { 0xc00000 } else { 0 };
    cpu.mem_write(RCC, &cr.to_le_bytes())?;
    cpu.mem_write(RCC2, &0x7f12_u32.to_le_bytes())?;
    cpu.mem_write(RCC + 0x58, &(clocks.usbsel << 12).to_le_bytes())?;
    cpu.reg_write(RegisterARM::MSP, SRAM.end - 256)?;
    cpu.reg_write(RegisterARM::PSP, SRAM.end - 512)?;
    cpu.reg_write(RegisterARM::CONTROL, control)?;
    if control == 2 {
        usb::seed_handoff(&mut cpu)?;
        cpu.reg_write(RegisterARM::PRIMASK, 1)?;
    }
    #[cfg(test)]
    reset_comparison::observe(&mut cpu)?;
    Ok((cpu, vectors.reset))
}

// Model completion of the USB setup stage at a single fixed callback.
fn request(cpu: &mut Cpu<'_>, setup: [u8; 8]) -> Result<Option<[u8; 16]>> {
    let context = cpu.context_init()?;
    cpu.reg_write(
        RegisterARM::R0,
        u32::from_le_bytes(setup[..4].try_into()?) as u64,
    )?;
    cpu.reg_write(
        RegisterARM::R1,
        u32::from_le_bytes(setup[4..].try_into()?) as u64,
    )?;
    cpu.reg_write(RegisterARM::LR, CALL_RETURN_SENTINEL | 1)?;
    cpu.emu_start(DIAGNOSTIC_SETUP | 1, CALL_RETURN_SENTINEL, 500_000, 1024)?;
    ensure!(
        cpu.reg_read(RegisterARM::PC)? == CALL_RETURN_SENTINEL,
        "USB callback exceeded budget"
    );
    let reply = cpu.reg_read(RegisterARM::R0)?;
    cpu.context_restore(&context)?;
    if reply == 0 {
        return Ok(None);
    }
    ensure!(
        matches!(
            (setup, reply),
            (REQUEST, DIAGNOSTIC_REPLY) | (CONFIG, CONFIG_REPLY) | (BANKS, BANK_REPLY)
        ) && SRAM.contains(&reply)
            && reply + 16 <= SRAM.end,
        "Unexpected report pointer"
    );
    let mut bytes = [0; 16];
    cpu.mem_read(reply, &mut bytes)?;
    Ok(Some(bytes))
}

fn diagnostic(cpu: &mut Cpu<'_>) -> Result<Value> {
    let data = request(cpu, REQUEST)?.context("Expected EP0 report")?;
    ensure!(&data[..3] == b"RF\x01", "Invalid diagnostic format");
    let polls = u32::from_le_bytes(data[8..12].try_into()?);
    ensure!(
        polls as usize == cpu.get_data().bus.polls,
        "Poll count mismatch"
    );
    let config = request(cpu, CONFIG)?.context("Expected configuration snapshot")?;
    let [clock, mode, cr1, cr2] = config
        .as_chunks::<4>()
        .0
        .first_chunk::<4>()
        .unwrap()
        .map(u32::from_le_bytes);
    if data[3] == 0 {
        ensure!(
            clock == word(cpu, RCC + 8)?
                && mode == word(cpu, GPIO)? & 0xffc0
                && cr1 == word(cpu, SPI)?
                && cr2 == word(cpu, SPI + 4)?,
            "Diagnostic snapshot mismatch"
        );
    } else {
        ensure!(
            config == [0; 16],
            "Configuration reported after failed initialization"
        );
    }
    Ok(json!({
        "version":data[2],"error":data[3],"transfers":data[4],"spi":data[5],
        "bytes":u16::from_le_bytes(data[6..8].try_into()?),"status_reads":polls,
        "last_status":u32::from_le_bytes(data[12..].try_into()?),
        "config":{"rcc_cfgr":format!("{clock:#010X}"),"gpiob_moder_masked":format!("{mode:#06X}"),
            "spi1_cr1":format!("{cr1:#06X}"),"spi1_cr2":format!("{cr2:#06X}")}
    }))
}

fn frame(bus: &Bus) -> Result<Framebuffer> {
    bus.finish()?;
    ensure!(bus.transfers.len() == 58, "Expected 58 LCD transfers");
    let packets = &bus.transfers;
    let commands = [
        vec![0xe2],
        vec![0xa2],
        vec![0xa1],
        vec![0xc0],
        vec![0x24],
        vec![0x81, 0x28],
        vec![0x2f],
        vec![0xa6],
        vec![0xaf],
        vec![0x40],
    ];
    ensure!(
        packets[..7]
            .iter()
            .chain(&packets[31..34])
            .eq(commands.map(PanelTransfer::Command).iter()),
        "Panel command order mismatch"
    );
    ensure!(
        decode_frame(&packets[7..31])?.bytes() == [0; 1024],
        "Initial LCD clear mismatch"
    );
    decode_frame(&packets[34..])
}

pub fn native_display(image: &ApplicationImage) -> Result<(Framebuffer, Value)> {
    let mut cpu = boot(image.bytes(), 0xa5, 2, Fault::None)?;
    let screen = frame(&cpu.get_data().bus)?;
    let reference = CustomFirmware::power_on()?;
    ensure!(
        &screen == reference.display(),
        "LCD disagrees with virtual waiting screen"
    );
    let status = diagnostic(&mut cpu)?;
    let usb = usb::verify(&mut cpu)?;
    let music = music::check(&mut cpu)?;
    ensure!(
        status["error"] == 0 && status["transfers"] == 58 && status["bytes"] == 2107,
        "Incorrect panel report"
    );
    Ok((
        screen,
        json!({
            "image_bytes":IMAGE.len(),
            "flash_ready":false,
            "matches_waiting_bytes":1024,
            "usb_setup_simulated":true,
            "usb_controller":usb,
            "attachment_probe":usb::probe_attachment(image.bytes())?,
            "music":music,
            "hardware":{
                "inherited_irq_cleanup_checked":true,
                "usb_systick_equal_priority":true,
                "inherited_sleep_policy_cleared":true,
                "inherited_usb_cleanup_checked":true,
                "phy_delay_nops":cpu.get_data().phy_nops,
                "crs_sof_configured":word(&cpu,0x4000_6c04)?==0x2022_bb7f,
                "physical_usb_verified":false,
                "contact_reads":cpu.get_data().scans,
                "matrix_sweeps":cpu.get_data().scans/16,
                "led_dma_frames":cpu.get_data().led_frames,
                "led_period_ticks":word(&cpu,0x4000_042c)?+1,
                "usbsel":word(&cpu,RCC+0x58)?>>12&3,
                "dppu":word(&cpu,0x4000_5c58)?&0x8000!=0
            },
            "diagnostic":status,
            "unverified":["part and board revision","physical clocks, pin routing and LCD timing",
                "USB device stack and interrupt delivery","loader handoff, image acceptance, storage and recovery"]
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Only for the explicitly selected bank display image"]
    fn verify_bank_display_image() -> Result<()> {
        ensure!(
            option_env!("RF_BANK_DISPLAY") == Some("1") && cfg!(feature = "private-usb-test"),
            "Wrong image profile"
        );
        let reference =
            ApplicationImage::open(std::path::Path::new(crate::firmware::DEFAULT_PACKAGE))?;
        for (fill, control) in [(0x5a, 0), (0xa5, 2)] {
            for fault in [Fault::None, Fault::UsbClock, Fault::Transmit] {
                let mut cpu = boot(reference.bytes(), fill, control, fault)?;
                assert_eq!(word(&cpu, 0xe000_e010)?, 0);
                if fault != Fault::Transmit {
                    let bus = &cpu.get_data().bus;
                    bus.finish()?;
                    assert_eq!(bus.transfers.len(), 82);
                    let page = decode_frame(&bus.transfers[58..])?;
                    assert_ne!(page, decode_frame(&bus.transfers[34..58])?);
                }
                if fault != Fault::UsbClock {
                    usb::enumerate(&mut cpu)?;
                    let reply =
                        usb::transact(&mut cpu, BANKS, 8)?.context("Missing bank response")?;
                    assert_eq!(&reply[..6], b"RF\x01B\x00\x01");
                    let text = usb::transact(&mut cpu, [128, 6, 3, 3, 9, 4, 255, 0], 8)?
                        .context("Missing label")?;
                    assert_eq!(usb::string_value(&text)?, "SMALL 256 KiB single");
                }
                assert_eq!((cpu.get_data().scans, cpu.get_data().led_frames), (0, 0));
            }
        }
        // Never replace the artifacts from the failed physical trial.
        let path = std::path::Path::new("out/bank-display-candidate");
        std::fs::create_dir_all(path)?;
        std::fs::write(
            path.join("probe.elf"),
            include_bytes!(concat!(env!("OUT_DIR"), "/native-firmware.elf")),
        )?;
        std::fs::write(path.join("probe.bin"), IMAGE)?;
        Ok(())
    }

    #[test]
    fn native_reset_matches_virtual_display_and_rejects_other_requests() -> Result<()> {
        let reference = CustomFirmware::power_on()?;
        for control in [0, 2] {
            for fill in [0xa5, 0x5a] {
                let mut cpu = boot(IMAGE, fill, control, Fault::None)?;
                assert_eq!(frame(&cpu.get_data().bus)?, *reference.display());
                let before = diagnostic(&mut cpu)?;
                assert_eq!(before["error"], 0);
                for index in 0..8 {
                    let mut invalid = REQUEST;
                    invalid[index] ^= 0x80;
                    assert!(request(&mut cpu, invalid)?.is_none());
                }
                assert_eq!(diagnostic(&mut cpu)?, before);
            }
        }
        Ok(())
    }

    #[test]
    fn oscillator_poll_limits_and_inherited_mux_are_independent() -> Result<()> {
        for (selector, running, delay, expected) in [
            (0, true, 0, true),
            (1, false, 8191, true),
            (2, false, 8192, false),
        ] {
            let profile = ClockProfile {
                usbsel: selector,
                hsi48_running: running,
                waits: ClockWaits {
                    hsi16: 9,
                    switch: 17,
                    hsi48: delay,
                },
            };
            let mut cpu = boot_with_clocks(
                IMAGE,
                IMAGE,
                0x5a,
                2,
                Fault::None,
                bank_probe::DEFAULT,
                profile,
            )?;
            assert_eq!(word(&cpu, RCC2)? & 0x7f3f, 0);
            assert_eq!(word(&cpu, 0xe000_e100)? & 256 != 0, expected);
            assert_eq!(diagnostic(&mut cpu)?["error"], 0);
            interrupt::tick(&mut cpu)?;
            if expected {
                usb::enumerate(&mut cpu)?;
            } else {
                assert_eq!(word(&cpu, RCC + 0x2c)? & 0x2000, 0x2000);
                assert_eq!(word(&cpu, 0x4000_5c58)?, 0);
            }
        }
        Ok(())
    }

    #[test]
    fn switch_timeout_preserves_usb_diagnostics_without_panel_writes() -> Result<()> {
        let mut cpu = boot_with_clocks(
            IMAGE,
            IMAGE,
            0xa5,
            2,
            Fault::None,
            bank_probe::DEFAULT,
            ClockProfile {
                waits: ClockWaits {
                    switch: 8192,
                    ..Default::default()
                },
                ..Default::default()
            },
        )?;
        assert_eq!(diagnostic(&mut cpu)?["error"], 1);
        assert!(cpu.get_data().bus.transfers.is_empty());
        usb::enumerate(&mut cpu)?;
        let status = usb::transact(&mut cpu, REQUEST, 8)?.context("Missing clock error")?;
        assert_eq!(&status[..4], b"RF\x01\x01");
        Ok(())
    }

    #[test]
    fn usb_clock_timeout_leaves_the_display_running_and_usb_masked() -> Result<()> {
        let mut cpu = boot(IMAGE, 0xa5, 2, Fault::UsbClock)?;
        assert_eq!(word(&cpu, 0xe000_e100)? & 256, 0);
        assert_eq!(word(&cpu, RCC + 0x3c)? & 8192, 0);
        assert!(usb::reset(&mut cpu).is_err());
        interrupt::tick(&mut cpu)?;
        assert_eq!(
            frame(&cpu.get_data().bus)?,
            *CustomFirmware::power_on()?.display()
        );
        Ok(())
    }

    #[test]
    fn stalled_led_dma_leaves_usb_and_scanning_available() -> Result<()> {
        let mut cpu = boot(IMAGE, 0x5a, 0, Fault::LedDma)?;
        usb::verify(&mut cpu)?;
        // verify ends with a bus reset. Reconfigure EP2 before ticking MIDI.
        usb::enumerate(&mut cpu)?;
        interrupt::tick(&mut cpu)?;
        assert!(cpu.get_data().scans >= 16);
        assert!(cpu.get_data().led_colors.is_none());
        assert_eq!(word(&cpu, 0x4002_0048)?, 1034);
        Ok(())
    }

    #[test]
    fn failed_clock_tx_rx_or_busy_produce_bounded_diagnostics() -> Result<()> {
        for (fault, code) in [
            (Fault::Clock, 1),
            (Fault::Transmit, 2),
            (Fault::Receive, 3),
            (Fault::Busy, 4),
        ] {
            let mut cpu = boot(IMAGE, 0xa5, 0, fault)?;
            let report = diagnostic(&mut cpu)?;
            assert_eq!(report["error"], code);
            assert_eq!(report["transfers"], 0);
            usb::verify(&mut cpu)?;
            assert!(cpu.get_data().bus.polls <= 1028);
            assert!(frame(&cpu.get_data().bus).is_err());
        }
        Ok(())
    }
}

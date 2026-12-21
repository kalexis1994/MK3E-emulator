//! Differentiate observed boot milestones without changing the guest or emulating the loader.
use super::*;
use serde::Serialize;
use sha2::{Digest, Sha256};

mod observations;
#[cfg(test)]
mod tests;
use observations::{Event, Trace};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Nominal,
    DisplayClockTimeout,
    SpiTransmitTimeout,
    SpiReceiveTimeout,
    SpiBusyTimeout,
    StopAtFlashSizeRead,
    UsbClockTimeout,
    BothClocksTimeout,
}

const SCENARIOS: [Scenario; 8] = [
    Scenario::Nominal,
    Scenario::DisplayClockTimeout,
    Scenario::SpiTransmitTimeout,
    Scenario::SpiReceiveTimeout,
    Scenario::SpiBusyTimeout,
    Scenario::StopAtFlashSizeRead,
    Scenario::UsbClockTimeout,
    Scenario::BothClocksTimeout,
];

impl Scenario {
    fn fault(self) -> Fault {
        match self {
            Self::Nominal | Self::StopAtFlashSizeRead => Fault::None,
            Self::DisplayClockTimeout | Self::BothClocksTimeout => Fault::Clock,
            Self::SpiTransmitTimeout => Fault::Transmit,
            Self::SpiReceiveTimeout => Fault::Receive,
            Self::SpiBusyTimeout => Fault::Busy,
            Self::UsbClockTimeout => Fault::UsbClock,
        }
    }
}

#[derive(Serialize)]
struct Run {
    scenario: Scenario,
    handoff: &'static str,
    events: Vec<Event>,
    reached_idle: bool,
    waiting_frame_matched: bool,
    #[serde(skip)]
    additional_frame: Option<Framebuffer>,
    lcd_transfers: usize,
    dplus_enabled: bool,
    ep0_panel_status: Option<u8>,
}

fn read_attached_status(cpu: &mut Cpu<'_>) -> Result<u8> {
    usb::enumerate(cpu)?;
    let reply = usb::transact(cpu, REQUEST, 8)?.context("Missing panel status over EP0")?;
    ensure!(
        reply.len() == 16 && &reply[..3] == b"RF\x01",
        "Invalid panel status"
    );
    Ok(reply[3])
}

fn run(reference: &[u8], waiting: &Framebuffer, scenario: Scenario, warm: bool) -> Result<Run> {
    let mut clocks = ClockProfile::default();
    if scenario == Scenario::BothClocksTimeout {
        clocks.waits.hsi48 = u16::MAX;
    }
    let stop_early = scenario == Scenario::StopAtFlashSizeRead;
    let (mut cpu, reset) = prepare_boot(
        IMAGE,
        reference,
        if warm { 0xa5 } else { 0x5a },
        if warm { 2 } else { 0 },
        scenario.fault(),
        bank_probe::DEFAULT,
        clocks,
    )?;
    let trace = Trace::install(&mut cpu, stop_early)?;
    cpu.emu_start(reset, PARK, 2_000_000, 1_500_000)
        .context("Native boot trace")?;
    if let Some(error) = cpu.get_data_mut().error.take() {
        bail!("{error}");
    }
    let idle = cpu.reg_read(RegisterARM::PC)? == PARK;
    let events = trace.finish(&mut cpu, idle)?;
    ensure!(
        events.first().map(|e| e.stage) == Some("vtor"),
        "Missing vector relocation"
    );
    if stop_early {
        ensure!(
            !idle && events.last().map(|e| e.stage) == Some("flash_size_read"),
            "Did not stop on the factory read"
        );
    } else {
        ensure!(idle, "Startup missed idle");
        interrupt::check_entry(&cpu)?;
        usb::check_handoff(&mut cpu)?;
    }
    let packets = &cpu.get_data().bus.transfers;
    let lcd_transfers = packets.len();
    let waiting_frame_matched = if lcd_transfers >= 58 {
        ensure!(
            decode_frame(&packets[34..58])? == *waiting,
            "Unexpected waiting screen"
        );
        true
    } else {
        false
    };
    let additional_frame = (lcd_transfers > 58)
        .then(|| decode_frame(&packets[58..]))
        .transpose()?;
    let dplus_enabled = word(&cpu, 0x4000_5c58)? & 0x8000 != 0;
    let ep0_panel_status = if dplus_enabled && idle {
        let status = read_attached_status(&mut cpu)?;
        ensure!(
            cpu.get_data().bus.transfers.len() == lcd_transfers,
            "USB enumeration changed LCD transfers"
        );
        Some(status)
    } else {
        None
    };
    Ok(Run {
        scenario,
        handoff: if warm {
            "psp_stale_usb"
        } else {
            "msp_inactive_usb"
        },
        events,
        reached_idle: idle,
        waiting_frame_matched,
        additional_frame,
        lcd_transfers,
        dplus_enabled,
        ep0_panel_status,
    })
}

fn trial_match(hash: &str) -> Result<Option<String>> {
    let trials: Value = serde_json::from_str(include_str!(
        "../../../../tests/fixtures/display-trials.json"
    ))?;
    let trials = trials.as_object().context("Missing trial records")?;
    Ok(trials
        .iter()
        .find(|(_, trial)| trial["payload_sha256"] == hash)
        .map(|(version, _)| version.clone()))
}

pub fn diagnose_boot(
    image: &ApplicationImage,
) -> Result<(Value, Vec<(&'static str, Framebuffer)>)> {
    let guest = CustomFirmware::power_on()?;
    let mut runs = Vec::new();
    for scenario in SCENARIOS {
        for warm in [false, true] {
            runs.push(run(image.bytes(), guest.display(), scenario, warm)?);
        }
    }
    let mut screens = Vec::new();
    for (scenario, file_name) in [
        (Scenario::Nominal, "boot-display.png"),
        (Scenario::UsbClockTimeout, "boot-display-timeout.png"),
    ] {
        let mut matching = runs.iter().filter(|run| run.scenario == scenario);
        let first = matching.next().context("Missing MSP observation")?;
        let second = matching.next().context("Missing PSP observation")?;
        ensure!(
            first.waiting_frame_matched
                && second.waiting_frame_matched
                && first.additional_frame == second.additional_frame,
            "LCD depended on initial stack selection"
        );
        if let Some(page) = &first.additional_frame {
            screens.push((file_name, page.clone()));
        }
    }
    screens.push(("boot-waiting.png", guest.display().clone()));
    let hash = format!("{:x}", Sha256::digest(IMAGE));
    let report = json!({
        "scope": "Unicorn starts at the application vector. No loader or physical I/O.",
        "image_bytes": IMAGE.len(),
        "payload_sha256": hash,
        "exact_trial_payload": trial_match(&hash)?,
        "display_only": option_env!("RF_BANK_DISPLAY") == Some("1"),
        "private_usb_test": cfg!(feature = "private-usb-test"),
        "physical_entry_verified": false,
        "flash_ready": false,
        "captures": screens.iter().map(|(name, _)| name).collect::<Vec<_>>(),
        "runs": runs,
    });
    Ok((report, screens))
}

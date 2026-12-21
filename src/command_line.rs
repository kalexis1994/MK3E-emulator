use crate::{interface, output_files};
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use keylab61_lab::{
    display::Scene,
    emulation::{probe_unmodeled_hardware, render_scene, simulate_board},
    firmware::{ApplicationImage, DEFAULT_PACKAGE, routines::ROUTINES},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(
    about = "Inspect and emulate KeyLab Essential 61 mk3 firmware offline",
    version
)]
struct Arguments {
    #[arg(long,global=true,default_value=DEFAULT_PACKAGE)]
    firmware: PathBuf,
    #[arg(long, global = true, default_value = "out")]
    output: PathBuf,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Boot the keyboard, open the scene editor or resume from a gesture sequence.
    Gui {
        /// Start on the custom ARM firmware tab.
        #[arg(long, conflicts_with_all = ["scene", "replay"])]
        custom: bool,
        /// Use the native ARM, simulated MIDI and LED planes on the Custom tab.
        #[arg(long,conflicts_with_all=["scene","replay","custom"])]
        native: bool,
        #[arg(long)]
        scene: Option<PathBuf>,
        #[arg(long, conflicts_with = "scene")]
        replay: Option<PathBuf>,
    },
    /// Capture the original LCD after each gesture.
    Replay { script: PathBuf },
    /// Compare firmware block entries reached by independent replays.
    Survey {
        #[arg(required = true)]
        scripts: Vec<PathBuf>,
    },
    /// Render an ordered JSON scene and compare captured SPI data to RAM.
    #[command(alias = "run")]
    Render {
        #[arg(long)]
        scene: Option<PathBuf>,
    },
    /// Simulate board initialization and timed tasks.
    Board {
        #[arg(long, default_value_t = 32)]
        ticks: u32,
    },
    /// Show the first peripheral access without the board model.
    Boundary,
    /// Inspect the stock update container and compare the virtual ARM image offline.
    PackageAudit,
    /// Compare stock board evidence with an isolated ARM startup experiment.
    BoardProfile,
    /// Record ordered bus events during the original display startup.
    LcdTrace,
    /// Count stock reset-to-USB instructions and compare offline startup scenarios.
    BootTimeline,
    /// Single-step archived diagnostic builds and check stock reset flag visibility.
    EntryObservations,
    /// Replay the Update USB profile and evaluate the OpenLab file checks offline.
    ReplayUpdate {
        /// Also verify all matching status-*/events.jsonl files under this directory.
        #[arg(long)]
        captures: Option<PathBuf>,
        /// Recheck the KeyLab member facts against pinned local archives under this directory.
        #[arg(long)]
        archives: Option<PathBuf>,
    },
    /// Run the independent ARM display driver and simulated diagnostic request.
    NativeLcd,
    /// Compare native ARM startup observations under controlled faults, offline.
    DiagnoseBoot,
    /// Check an isolated ARM pad signal against the stock LED encoder in Unicorn.
    EntrySignal,
    /// Decode the isolated 0.0.4 ARM probe from simulated LCD pin transitions.
    GpioDisplay,
    /// Replay an early one-page signal on a previously initialized LCD, offline.
    WarmDisplay,
    /// Compare unmodified stock startup with a temporary first-page RAM marker in Unicorn.
    StockMarker,
    /// Build and replay the fixed RF TEST 61-key control with both additive sums, offline.
    LogoTrial,
    /// Replay and export the build 746 Rust startup display test, offline.
    RustSplash,
    /// Exercise the RF 05 entry marker over a simulated control endpoint.
    UsbEntry,
    /// Trace RF 06 from its first instruction with only flash and SRAM mapped.
    EarlyEntry,
    /// Measure the RF 07 guest's five USB pull-up pulses using modeled SysTick.
    PortPulse,
    /// Run the RF 08 register-only delay before the port marker.
    EntryDelay,
    /// Rehearse native installation and restoration on a RAM-only flash model.
    RehearseInstall,
    /// Print verified firmware addresses.
    Map,
    /// Inspect a named routine or hexadecimal address.
    #[command(alias = "disasm")]
    Disassemble {
        routine: String,
        #[arg(long, default_value_t = 24)]
        count: usize,
    },
}

fn read_scene(path: Option<&Path>) -> Result<String> {
    match path {
        Some(path) => {
            fs::read_to_string(path).with_context(|| format!("Cannot read {}", path.display()))
        }
        None => Ok(include_str!("../examples/velvet-keys.json").to_owned()),
    }
}

pub fn run() -> Result<()> {
    let args = Arguments::parse();
    if let Some(Command::ReplayUpdate { captures, archives }) = &args.command {
        let report = keylab61_lab::emulation::replay_update_with_archives(
            captures.as_deref(),
            archives.as_deref(),
        )?;
        output_files::write_json(&args.output, "update-replay.json", &report)?;
        println!("{}", report["summary"]);
        return Ok(());
    }
    let image = ApplicationImage::open(&args.firmware)?;
    let output = args.output;
    match args.command.unwrap_or(Command::Gui {
        custom: false,
        native: false,
        scene: None,
        replay: None,
    }) {
        Command::ReplayUpdate { .. } => unreachable!("Handled before opening firmware"),
        Command::Gui {
            custom,
            native,
            scene,
            replay,
        } => {
            let gestures = replay
                .as_deref()
                .map(crate::panel_replay::load)
                .transpose()?
                .unwrap_or_default();
            interface::open(
                image,
                read_scene(scene.as_deref())?,
                output,
                if custom || native {
                    interface::Workspace::Custom
                } else if scene.is_some() {
                    interface::Workspace::Scene
                } else {
                    interface::Workspace::Arturia
                },
                gestures,
                native,
            )?;
        }
        Command::Survey { scripts } => crate::firmware_survey::run(&image, &scripts, &output)?,
        Command::Replay { script } => crate::panel_replay::capture(&image, &script, &output)?,
        Command::Render { scene } => {
            let scene = Scene::parse(&read_scene(scene.as_deref())?)?;
            let result = render_scene(&image, &scene)?;
            output_files::write_scene_outputs(&output, &image, &scene, &result)?;
            println!(
                "Verified {} display bytes from {} SPI transfers. Saved to {}",
                result.frame.bytes().len(),
                result.trace.transfers.len(),
                output.display()
            );
        }
        Command::Board { ticks } => {
            let report = simulate_board(&image, ticks)?;
            output_files::write_json(&output, "board.json", &report)?;
            println!(
                "{} synthetic ticks, {} register addresses, {} matching startup transfers",
                report.execution.synthetic_ticks,
                report.execution.register_accesses.len(),
                report.execution.initialization.len()
            );
        }
        Command::Boundary => println!("{}", probe_unmodeled_hardware(&image)?),
        Command::RehearseInstall => {
            let report = keylab61_lab::emulation::rehearse_install(&image)?;
            output_files::write_json(&output, "rehearse-install.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::EntryDelay => {
            let report = keylab61_lab::emulation::check_entry_delay(&image)?;
            output_files::write_json(&output, "entry-delay.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::PortPulse => {
            let report = keylab61_lab::emulation::check_port_pulse(&image)?;
            output_files::write_json(&output, "port-pulse.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::EarlyEntry => {
            let report = keylab61_lab::emulation::check_early_entry(&image)?;
            output_files::write_json(&output, "early-entry.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::UsbEntry => {
            let report = keylab61_lab::emulation::check_usb_entry(&image)?;
            output_files::write_json(&output, "usb-entry.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::RustSplash => {
            let (preview, report) =
                keylab61_lab::firmware::package_audit::build_rust_splash(&args.firmware, &output)?;
            preview.save_preview(&output.join("rust-splash.png"))?;
            output_files::write_json(&output, "rust-splash.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::LogoTrial => {
            let (preview, report) =
                keylab61_lab::firmware::package_audit::build_logo_trial(&args.firmware, &output)?;
            preview.save_preview(&output.join("logo-trial.png"))?;
            output_files::write_json(&output, "logo-trial.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::StockMarker => {
            let (before, after, report) = keylab61_lab::emulation::check_stock_marker(&image)?;
            before.save_preview(&output.join("stock-baseline.png"))?;
            after.save_preview(&output.join("stock-marker.png"))?;
            output_files::write_json(&output, "stock-marker.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::WarmDisplay => {
            let (frame, report) = keylab61_lab::emulation::check_warm_display(&image)?;
            frame.save_preview(&output.join("warm-display.png"))?;
            output_files::write_json(&output, "warm-display.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::GpioDisplay => {
            let (frame, report) = keylab61_lab::emulation::check_gpio_display(&image)?;
            frame.save_preview(&output.join("gpio-display.png"))?;
            output_files::write_json(&output, "gpio-display.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::EntrySignal => {
            let report = keylab61_lab::emulation::check_entry_signal(&image)?;
            output_files::write_json(&output, "entry-signal.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::DiagnoseBoot => {
            let (report, screens) = keylab61_lab::emulation::diagnose_boot(&image)?;
            output_files::write_json(&output, "boot-diagnostics.json", &report)?;
            for (name, frame) in screens {
                frame.save_preview(&output.join(name))?;
            }
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::NativeLcd => {
            let (frame, report) = keylab61_lab::emulation::native_display(&image)?;
            output_files::write_json(&output, "native-lcd.json", &report)?;
            frame.save_preview(&output.join("native-lcd.png"))?;
            let [normal, timeout] = keylab61_lab::emulation::local_bank_previews(&image)?;
            normal.save_preview(&output.join("native-banks.png"))?;
            timeout.save_preview(&output.join("native-banks-clock-timeout.png"))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::EntryObservations => {
            let report = keylab61_lab::emulation::inspect_entry_observations(&image)?;
            output_files::write_json(&output, "entry-observations.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::BootTimeline => {
            let report = keylab61_lab::emulation::boot_timeline(&image)?;
            output_files::write_json(&output, "boot-timeline.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::LcdTrace => {
            let report = keylab61_lab::emulation::trace_display(&image)?;
            output_files::write_json(&output, "lcd-trace.json", &report)?;
            println!("{}", report["summary"]);
        }
        Command::BoardProfile => {
            let report = keylab61_lab::emulation::inspect_board_profile(&image)?;
            output_files::write_json(&output, "board-profile.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::PackageAudit => {
            let report = keylab61_lab::firmware::package_audit::inspect(&args.firmware, &image)?;
            output_files::write_json(&output, "package-audit.json", &report)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::Map => println!("{}", serde_json::to_string_pretty(&image.address_map())?),
        Command::Disassemble { routine, count } => {
            let address = ROUTINES
                .iter()
                .find(|entry| entry.name.eq_ignore_ascii_case(&routine))
                .map(|entry| entry.address)
                .or_else(|| u64::from_str_radix(routine.trim_start_matches("0x"), 16).ok())
                .context("Expected a routine from the address map or a hexadecimal address")?;
            println!("{}", image.disassemble(address, count)?);
        }
    }
    Ok(())
}

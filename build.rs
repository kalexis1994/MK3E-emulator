//! Build independent ARM experiments for the offline emulator.
use std::{env, path::PathBuf, process::Command};
#[path = "build_support/elf.rs"]
mod elf;

fn main() {
    println!("cargo:rerun-if-env-changed=RF_SMALL_MIDI");
    println!("cargo:rerun-if-env-changed=RF_BANK_DISPLAY");
    println!("cargo:rerun-if-changed=build_support/elf.rs");
    compile_arm_image("custom-firmware", "keylab_custom", "bin");
    let splash = compile_arm_image("rust-splash", "keylab_rust_splash", "elf");
    for section in ["startup_display_call", "rust_display"] {
        let status = Command::new(llvm_tool("llvm-objcopy"))
            .args(["-O", "binary", &format!("--only-section=.{section}")])
            .arg(&splash)
            .arg(splash.with_file_name(format!("{section}.bin")))
            .status()
            .expect("Read display section");
        assert!(status.success(), "Could not read {section}");
    }
    let probe = compile_arm_image("startup-probe", "keylab_startup_probe", "elf");
    extract_flash_image(probe);
    let native = compile_arm_image("native-firmware", "keylab_native", "elf");
    let entry = compile_arm_image("entry-probe", "keylab_entry_probe", "elf");
    export_symbols(&entry, &["marker_stop", "hold_frame", "hold_loop"]);
    extract_flash_image(entry);
    let gpio = compile_arm_image("gpio-display-probe", "keylab_gpio_display", "elf");
    export_symbols(&gpio, &["gpio_stop"]);
    extract_flash_image(gpio);
    let warm = compile_arm_image("warm-display-probe", "keylab_warm_display", "elf");
    export_symbols(&warm, &["marker_stop"]);
    extract_flash_image(warm);
    let usb_entry = compile_arm_image("usb-entry-probe", "keylab_usb_entry", "elf");
    export_symbols(&usb_entry, &["poll_start", "poll_end", "entry_failed"]);
    extract_flash_image(usb_entry);
    let early = compile_arm_image("early-entry-probe", "keylab_early_entry", "elf");
    export_symbols(
        &early,
        &[
            "reset",
            "first_step",
            "record_started",
            "entry_committed",
            "entry_record",
            "unexpected_interrupt",
        ],
    );
    extract_flash_image(early);
    let pulse = compile_arm_image("port-pulse-probe", "keylab_port_pulse", "elf");
    export_symbols(&pulse, &["entry_committed", "entry_record", "pulse_stop"]);
    extract_flash_image(pulse);
    let delay = compile_arm_image("entry-delay-probe", "keylab_entry_delay", "elf");
    export_symbols(
        &delay,
        &[
            "delay_loop",
            "delay_done",
            "entry_committed",
            "entry_record",
            "pulse_stop",
        ],
    );
    extract_flash_image(delay);
    export_symbols(
        &native,
        &[
            "park",
            "diagnostic_setup",
            "usb_pullup",
            "DIAGNOSTIC_REPLY",
            "CONFIG_REPLY",
            "BANK_REPLY",
            "LED_PLANES",
            "wake",
        ],
    );
    extract_flash_image(native);
}

fn compile_arm_image(directory: &str, crate_name: &str, extension: &str) -> PathBuf {
    let delayed = directory == "entry-delay-probe";
    let source = if delayed {
        "port-pulse-probe"
    } else {
        directory
    };
    println!("cargo:rerun-if-changed={source}");
    let output =
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{directory}.{extension}"));
    let native = directory == "native-firmware";
    let private_test = native && env::var_os("CARGO_FEATURE_PRIVATE_USB_TEST").is_some();
    let display = native && env::var("RF_BANK_DISPLAY").as_deref() == Ok("1");
    let dma = native && env::var("RF_SMALL_MIDI").as_deref() == Ok("dma");
    let stream = dma || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("stream");
    let refresh = stream || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("refresh");
    let controls = refresh || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("controls");
    let velocity = controls || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("velocity");
    let performance =
        velocity || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("performance");
    let surface = performance || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("surface");
    let panel = surface || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("panel");
    let small_midi = panel || native && env::var("RF_SMALL_MIDI").as_deref() == Ok("1");
    assert!(
        !small_midi || (private_test && !display),
        "SMALL MIDI requires the dedicated private USB build"
    );
    assert!(
        !display || private_test,
        "Display probe needs the private USB profile"
    );
    if private_test {
        println!(
            "cargo:warning=Shared 1209:0001 identity for in-house USB tests only. Not unique. Do not redistribute devices."
        );
    }
    let layout = if native
        || matches!(
            directory,
            "entry-probe"
                | "gpio-display-probe"
                | "warm-display-probe"
                | "usb-entry-probe"
                | "early-entry-probe"
                | "port-pulse-probe"
                | "entry-delay-probe"
        ) {
        "startup-probe"
    } else {
        directory
    };
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .args([
            &format!("{source}/src/main.rs"),
            &format!("--crate-name={crate_name}"),
            "--edition=2024",
            "--target=thumbv6m-none-eabi",
            "-Cpanic=abort",
        ])
        .arg(if refresh {
            "-Copt-level=3"
        } else {
            "-Copt-level=s"
        })
        .args(dma.then_some("--cfg=display_dma"))
        .args(stream.then_some("--cfg=streaming_midi"))
        .args(refresh.then_some("--cfg=fast_refresh"))
        .args(velocity.then_some("-Clink-arg=--defsym=RF_IMAGE_ALIGNMENT=8"))
        .args([&format!("-Clink-arg=-T{layout}/memory.ld"), "-Dwarnings"])
        .args((extension == "bin").then_some("-Clink-arg=--oformat=binary"))
        .args(delayed.then_some("--cfg=entry_delay"))
        .args(native.then_some("-Clink-arg=--undefined=diagnostic_setup"))
        .args(native.then_some("-Clink-arg=--undefined=usb_pullup"))
        .args(private_test.then_some("--cfg=private_usb_test"))
        .args(display.then_some("--cfg=bank_display"))
        .args(small_midi.then_some("--cfg=small_midi"))
        .args(panel.then_some("--cfg=small_panel"))
        .args(surface.then_some("--cfg=full_panel"))
        .args(performance.then_some("--cfg=performance"))
        .args(velocity.then_some("--cfg=adjustable_settling"))
        .args(controls.then_some("--cfg=aux_controls"))
        .args(display.then_some("-Clink-arg=--undefined=LED_PLANES"))
        .arg("-o")
        .arg(&output)
        .status()
        .expect("Start the ARM firmware compiler");
    assert!(
        status.success(),
        "{directory} ARM build failed. Check rustup target add thumbv6m-none-eabi"
    );
    output
}

fn llvm_tool(name: &str) -> PathBuf {
    let sysroot = Command::new(env::var_os("RUSTC").unwrap())
        .args(["--print", "sysroot"])
        .output()
        .expect("Find Rust toolchain");
    assert!(sysroot.status.success());
    PathBuf::from(String::from_utf8(sysroot.stdout).unwrap().trim())
        .join("lib/rustlib")
        .join(env::var_os("HOST").unwrap())
        .join("bin")
        .join(name)
}

fn export_symbols(elf: &std::path::Path, names: &[&str]) {
    let output = Command::new(llvm_tool("llvm-nm"))
        .arg(elf)
        .output()
        .expect("Run llvm-nm");
    assert!(output.status.success(), "Cannot inspect native image");
    let table = String::from_utf8(output.stdout).unwrap();
    let mut symbols = String::new();
    for &name in names {
        let line = table
            .lines()
            .find(|l| l.split_whitespace().last() == Some(name))
            .expect("Missing native symbol");
        let address = u32::from_str_radix(line.split_whitespace().next().unwrap(), 16).unwrap();
        symbols.push_str(&format!(
            "const {}:u64=0x{address:08x};\n",
            name.to_ascii_uppercase()
        ));
    }
    std::fs::write(elf.with_extension("rs"), symbols).unwrap();
}

// Preserve the flash load address of RAM initializers when flattening the ELF.
fn extract_flash_image(elf: PathBuf) {
    let status = Command::new(llvm_tool("llvm-objcopy"))
        .args(["-O", "binary"])
        .arg(&elf)
        .arg(elf.with_extension("bin"))
        .status()
        .expect("Install llvm-tools-preview for the active Rust toolchain");
    assert!(status.success(), "Could not extract ARM load image");
    let executable = std::fs::read(&elf).expect("Read linked ELF");
    let flat = std::fs::read(elf.with_extension("bin")).expect("Read extracted flash image");
    let segments = elf::verify(&executable, &flat)
        .unwrap_or_else(|error| panic!("{}: {error}", elf.display()));
    if elf.file_stem().unwrap() == "native-firmware" {
        println!("cargo:rustc-env=NATIVE_FLASH_SEGMENTS={segments}");
    }
}

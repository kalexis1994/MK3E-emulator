//! Build independent ARM experiments for the offline emulator.
use std::{env, path::PathBuf, process::Command};
#[path = "firmware/build_support/elf.rs"]
mod elf;
#[path = "firmware/build_support/small_profile.rs"]
mod small_profile;
use small_profile::SmallProfile;
#[path = "firmware/build_support/native_image.rs"]
mod native_image;

fn main() {
    println!("cargo:rerun-if-env-changed=RF_SMALL_MIDI");
    println!("cargo:rerun-if-env-changed=RF_BANK_DISPLAY");
    for directory in [
        "build_support",
        "startup-probe",
        "native-firmware",
        "custom-firmware",
    ] {
        println!("cargo:rerun-if-changed=firmware/{directory}");
    }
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
    if !matches!(source, "native-firmware" | "custom-firmware") {
        println!("cargo:rerun-if-changed={source}");
    }
    let output =
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{directory}.{extension}"));
    if directory == "native-firmware" {
        let profile = SmallProfile::parse(env::var("RF_SMALL_MIDI").ok().as_deref())
            .expect("Unknown RF_SMALL_MIDI profile");
        native_image::compile(
            "firmware",
            &output,
            profile,
            env::var_os("CARGO_FEATURE_PRIVATE_USB_TEST").is_some(),
            env::var("RF_BANK_DISPLAY").as_deref() == Ok("1"),
        );
        return output;
    }
    // Keep the virtual guest's relative source paths stable in panic metadata.
    let guest = directory == "custom-firmware";
    let layout = if guest {
        "custom-firmware"
    } else if directory == "rust-splash" {
        directory
    } else {
        "firmware/startup-probe"
    };
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .current_dir(if guest { "firmware" } else { "." })
        .args([
            &format!("{source}/src/main.rs"),
            &format!("--crate-name={crate_name}"),
            "--edition=2024",
            "--target=thumbv6m-none-eabi",
            "-Cpanic=abort",
        ])
        .arg("-Copt-level=s")
        .args([&format!("-Clink-arg=-T{layout}/memory.ld"), "-Dwarnings"])
        .args((extension == "bin").then_some("-Clink-arg=--oformat=binary"))
        .args(delayed.then_some("--cfg=entry_delay"))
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

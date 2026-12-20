//! Cross-compile two independent ARM targets separately from the desktop binary.
use std::{env, path::PathBuf, process::Command};

fn main() {
    compile_arm_image("custom-firmware", "keylab_custom", "bin");
    let probe = compile_arm_image("startup-probe", "keylab_startup_probe", "elf");
    extract_flash_image(probe);
}

fn compile_arm_image(directory: &str, crate_name: &str, extension: &str) -> PathBuf {
    println!("cargo:rerun-if-changed={directory}");
    let output =
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{directory}.{extension}"));
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .args([
            &format!("{directory}/src/main.rs"),
            &format!("--crate-name={crate_name}"),
            "--edition=2024",
            "--target=thumbv6m-none-eabi",
            "-Cpanic=abort",
            "-Copt-level=s",
            &format!("-Clink-arg=-T{directory}/memory.ld"),
            "-Dwarnings",
        ])
        .args((extension == "bin").then_some("-Clink-arg=--oformat=binary"))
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

// Preserve the flash load address of RAM initializers when flattening the ELF.
fn extract_flash_image(elf: PathBuf) {
    let sysroot = Command::new(env::var_os("RUSTC").unwrap())
        .args(["--print", "sysroot"])
        .output()
        .expect("Find Rust toolchain");
    assert!(sysroot.status.success());
    let objcopy = PathBuf::from(String::from_utf8(sysroot.stdout).unwrap().trim())
        .join("lib/rustlib")
        .join(env::var_os("HOST").unwrap())
        .join("bin/llvm-objcopy");
    let status = Command::new(objcopy)
        .args(["-O", "binary"])
        .arg(&elf)
        .arg(elf.with_extension("bin"))
        .status()
        .expect("Install llvm-tools-preview for the active Rust toolchain");
    assert!(
        status.success(),
        "Could not extract startup probe load image"
    );
}

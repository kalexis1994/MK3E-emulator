//! Cross-compile the standalone ARM guest separately from the desktop binary.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=custom-firmware");
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("custom-firmware.bin");
    let status = Command::new(env::var_os("RUSTC").unwrap())
        .args([
            "custom-firmware/src/main.rs",
            "--crate-name=keylab_custom",
            "--edition=2024",
            "--target=thumbv6m-none-eabi",
            "-Cpanic=abort",
            "-Copt-level=s",
            "-Clink-arg=-Tcustom-firmware/memory.ld",
            "-Clink-arg=--oformat=binary",
            "-Dwarnings",
            "-o",
        ])
        .arg(output)
        .status()
        .expect("Start the ARM firmware compiler");
    assert!(
        status.success(),
        "ARM build failed. Check rustup target add thumbv6m-none-eabi"
    );
}

use anyhow::Result;
use keylab61_lab::{
    emulation::inspect_board_profile,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn build_746_supports_a_candidate_profile_and_an_offline_reset() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let report = inspect_board_profile(&ApplicationImage::open(&path)?)?;
    let registers = &report["observed_registers_with_g0_names"];
    assert_eq!(registers["TIM2_CR1"]["first_pc"], "0x080134D8");
    assert_eq!(registers["TIM2_CR1"]["writes"], 2);
    assert_eq!(
        report["port_d_pull_up_pins"],
        json!([0, 1, 2, 3, 4, 5, 6, 8, 9])
    );
    for register in ["TIM2_DIER", "TIM2_SR", "TIM2_CNT"] {
        assert!(report["irq15_reads"][register].as_u64().unwrap() > 0);
    }
    assert_eq!(report["interpretation"]["candidate"], "STM32G0B1");
    assert_eq!(report["interpretation"]["exact_mcu_confirmed"], false);
    let startup = &report["isolated_startup_probe"];
    assert_eq!(startup["vector_words_checked"], 48);
    assert_eq!(startup["stack"], "0x20024000");
    assert_eq!(startup["vtor"], "0x08007800");
    assert_eq!(startup["initial_stack_modes"], json!(["MSP", "PSP"]));
    assert_eq!(startup["remaining_sram_unchanged"], true);
    assert_eq!(report["flash_ready"], false);
    Ok(())
}

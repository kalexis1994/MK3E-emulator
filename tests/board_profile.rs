use anyhow::Result;
use keylab61_lab::{
    emulation::inspect_board_profile,
    firmware::{ApplicationImage, DEFAULT_PACKAGE},
};
use serde_json::json;
use std::path::PathBuf;

#[test]
fn stock_spi_and_native_reset_have_separate_matching_oracles() -> Result<()> {
    let path = std::env::var_os("KEYLAB_FIRMWARE")
        .map(PathBuf::from)
        .unwrap_or_else(|| DEFAULT_PACKAGE.into());
    let image = ApplicationImage::open(&path)?;
    let trace = keylab61_lab::emulation::trace_display(&image)?;
    assert_eq!(trace["summary"]["calls"], 58);
    assert_eq!(trace["summary"]["tx_bytes"], 2107);
    assert_eq!(trace["summary"]["stalled_bus_stopped"], true);
    assert_eq!(trace["summary"]["matches_fast_hook"], true);
    let attachment = &trace["summary"]["usb_attachment"];
    assert_eq!(attachment["pc"], "08014814");
    assert_eq!(attachment["completed_spi_transfers"], 58);
    assert_eq!(attachment["lcd_bytes"], 2107);
    // Same independent startup frame used by firmware_execution.rs.
    assert_eq!(
        attachment["startup_frame_sha256"],
        "a6b0748d1480ae6745a905cdcc7669795aae3006186776389e6d1c3f64374309"
    );
    assert_eq!(attachment["delay_ticks"], json!([6, 6]));
    assert_eq!(attachment["physical_timing_verified"], false);
    let events = trace["events"].as_array().unwrap();
    let delays: Vec<_> = events.iter().filter(|e| e["kind"] == "delay").collect();
    assert_eq!(delays.len(), 2);
    for delay in delays {
        assert_eq!(delay["stationary_poll_repeated"], true);
        assert_eq!(delay["argument"], 5);
        assert_eq!(delay["systick_control"], 7);
        assert_eq!(delay["systick_reload"], 63_999);
    }
    let pins = &trace["wiring"]["buttons"];
    for (i, pin) in [9, 10, 15, 8, 9].into_iter().enumerate() {
        assert_eq!(pins[i]["row_pb"], 14);
        assert_eq!(
            pins[i]["input_register"],
            if i < 3 { "50000010" } else { "50000410" }
        );
        assert_eq!(pins[i]["pin"], pin);
    }
    let (_, native) = keylab61_lab::emulation::native_display(&image)?;
    assert_eq!(native["matches_waiting_bytes"], 1024);
    let usb = &native["usb_controller"];
    assert_eq!(usb["dispatch"], "modeled MSP exception");
    assert_eq!(
        usb["bulk"],
        json!({"out":1,"in":129,"max_packet":64,"backpressure":true,"reply_kind":2})
    );
    assert!(usb["irq8_entries"].as_u64().unwrap() > 20);
    assert_eq!(native["flash_ready"], false);
    let hw = &native["hardware"];
    assert_eq!(hw["inherited_irq_cleanup_checked"], true);
    assert_eq!(hw["usb_systick_equal_priority"], true);
    assert_eq!(hw["inherited_sleep_policy_cleared"], true);
    assert_eq!(hw["inherited_usb_cleanup_checked"], true);
    assert_eq!(hw["phy_delay_nops"], 96);
    assert_eq!(hw["crs_sof_configured"], true);
    assert_eq!(native["usb_controller"]["matched_reports"], 3);
    assert_eq!(native["attachment_probe"]["pullup_cycle"], true);
    assert_eq!(
        native["attachment_probe"]["physical_enumeration_verified"],
        false
    );
    assert_eq!(hw["usbsel"], 0);
    assert_eq!(hw["dppu"], cfg!(feature = "private-usb-test"));
    assert_eq!(
        native["attachment_probe"]["normal_startup_attaches"],
        cfg!(feature = "private-usb-test")
    );
    assert_eq!(hw["led_period_ticks"], 20);
    assert!(hw["led_dma_frames"].as_u64().unwrap() > 1);
    assert!(hw["matrix_sweeps"].as_u64().unwrap() > 0);
    assert_eq!(hw["contact_reads"].as_u64().unwrap() % 16, 0);
    assert_eq!(native["music"]["survived_small_unlink"], true);
    assert_eq!(
        native["music"]["note_on"],
        json!([[9, 144, 60, 88], [9, 144, 61, 74]])
    );
    assert_eq!(native["music"]["lamps"]["physical_driver_verified"], false);
    let rehearsal = keylab61_lab::emulation::rehearse_install(&image)?;
    assert_eq!(rehearsal["flash_ready"], false);
    let transfer = &rehearsal["ram_transfer"];
    let bytes = rehearsal["native_bytes"].as_u64().unwrap();
    assert_eq!(transfer["block_bytes"], 64);
    assert_eq!(transfer["incomplete_prefixes_detected"], bytes.div_ceil(64));
    assert_eq!(transfer["payload_bytes"], bytes);
    assert_eq!(transfer["program_units"], bytes.div_ceil(8));
    assert_eq!(rehearsal["stock_ram_transfer"]["erased_padding_bytes"], 4);
    let capture = &rehearsal["official_usb_comparison"];
    assert_eq!(capture["observed_bytes"], 193_412);
    assert_eq!(capture["observed_blocks"], 3023);
    assert_eq!(capture["ram_payload_blocks"], 3022);
    assert_eq!(
        capture["indistinguishable_prefix_positions_by_length"],
        3022
    );
    assert_eq!(capture["payload_alone_matches_all_lengths"], false);
    assert_eq!(capture["remaining_lengths_match_ram_in_order"], true);
    assert_eq!(capture["wire_content_verified"], false);
    assert_eq!(capture["loader_acceptance_of_custom_image"], "unknown");
    let status = &capture["independent_status_comparison"];
    assert_eq!(status["total_replies"], 6048);
    assert_eq!(status["busy_idle_pairs"], capture["observed_blocks"]);
    assert_eq!(status["longest_getstatus"]["poll_ms"], 0);
    assert_eq!(status["last_getstatus"]["poll_ms"], 1);
    assert_eq!(status["application_boot_proven_by_status"], false);
    assert_eq!(rehearsal["physical_boot_verified"], false);
    let coverage = &rehearsal["recovery_coverage"];
    assert_eq!(coverage["after_block_write"], transfer["blocks"]);
    assert_eq!(coverage["after_page_erase"], rehearsal["pages"]);
    assert_eq!(
        coverage["exact_replays"],
        bytes.div_ceil(64) + bytes.div_ceil(2048)
    );
    assert_eq!(
        coverage["physical_dfu_reentry_verified_after_failure"],
        false
    );
    let controls = coverage["hypothetical_extra_page_erases"]
        .as_array()
        .unwrap();
    assert_eq!(controls.len(), 2);
    for (counterexample, start) in controls.iter().zip(["0x08007000", "0x08037000"]) {
        assert_eq!(counterexample["page_start"], start);
        assert_eq!(counterexample["application_restored"], true);
        assert_eq!(counterexample["unrecovered_bytes"], 2048);
    }
    assert_eq!(rehearsal["virtual_user_programs_preserved"], 6);
    let bank = &rehearsal["bank_diagnostic"];
    assert_eq!(bank["physical_bank_mapping_known"], false);
    assert_eq!(bank["distinct_local_screens_before_usb"], 6);
    assert_eq!(bank["profiles"].as_array().unwrap().len(), 6);
    assert_eq!(bank["profiles"][0]["decoded_banks"], 1);
    assert_eq!(bank["profiles"][1]["decoded_banks"], 2);
    assert!(bank["profiles"][5]["decoded_banks"].is_null());
    assert!(bank["profiles"][5]["modeled_layout"].is_null());
    for (idx, (native, stock)) in [(1, 1), (1, 2), (2, 1), (1, 1), (2, 2)]
        .into_iter()
        .enumerate()
    {
        let layout = &bank["profiles"][idx]["modeled_layout"];
        assert_eq!(layout["native_first_bank"], native);
        assert_eq!(layout["native_last_bank"], native);
        assert_eq!(layout["stock_last_bank"], stock);
        assert_eq!(layout["user_program_bank"], stock);
        assert_eq!(layout["protected_pages_unchanged"], true);
        let wrp = &layout["write_protection_model"];
        assert_eq!(wrp["prefix_physical_bank"], native);
        assert_eq!(wrp["prefix_pages"], 15);
        assert_eq!(wrp["covered_pages_in_full_case"], 15);
        assert_eq!(wrp["covered_pages_with_last_page_missing"], 14);
        assert_eq!(wrp["stock_pages_blocked_by_one_extra_page"], 1);
        if idx != 0 {
            assert_eq!(wrp["covered_pages_on_wrong_bank"], 0);
        }
        assert_eq!(
            wrp.get("actual_prefix_protected"),
            Some(&serde_json::Value::Null)
        );
    }
    assert_eq!(rehearsal["peripheral_reset_checked"], true);
    assert_eq!(
        rehearsal["usb_profiles"]["loader_acceptance_verified"],
        false
    );
    assert_eq!(rehearsal["outside_pages_unchanged"], true);
    assert_eq!(
        rehearsal["incomplete_prefixes_detected"],
        rehearsal["pages"]
    );
    assert_eq!(rehearsal["rejected_4096_byte_page_scenario"], true);
    assert_eq!(rehearsal["native_boots_with_lcd_systick_and_usb"], 2);
    assert_eq!(rehearsal["midi_and_pad_feedback_boots"], 2);
    Ok(())
}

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
    let hw = &report["hardware"];
    let storage = &report["storage_trace"];
    assert_eq!(storage["page_stride"], 2048);
    assert_eq!(storage["loader_erase_policy_observed"], false);
    let traces = storage["saves"].as_array().unwrap();
    assert_eq!(traces.len(), 6);
    for (save, page) in traces.iter().zip([123, 123, 122, 122, 121, 121]) {
        assert_eq!(save["program_bytes"], 2048);
        assert_eq!(save["page_number"], page);
        assert_eq!(save["bank_bit"], 0);
        assert_eq!(save["neighbor_unchanged"], true);
    }
    for (i, last) in [109, 301, 109].into_iter().enumerate() {
        assert_eq!(storage["address_conversion"][i]["application_first"], 15);
        assert_eq!(storage["address_conversion"][i]["application_last"], last);
    }
    assert_eq!(hw["bootloader_present"], false);
    assert_eq!(hw["physical_verification"], false);
    let entries = hw["application_entry"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    for (i, run) in entries.iter().enumerate() {
        assert_eq!(run["usbsel_in"], i);
        assert_eq!(run["usbsel_at_scheduler"], i);
        assert_eq!(run["usbsel_writes"], 0);
        let state = &run["before_constructors"];
        assert_eq!(state["sp"], "0x20024000");
        assert_eq!(state["control"], run["initial_control"]);
        assert_eq!(state["primask"], run["initial_primask"]);
    }
    assert_eq!(hw["clocks"]["hsi48_requested"], true);
    assert_eq!(hw["clocks"]["usb_gate"], true);
    assert_eq!(hw["clocks"]["dppu"], true);
    assert_eq!(
        hw["matrix"]["row_levels"],
        json!([2, 34, 10, 42, 6, 38, 0, 32, 8, 40, 4, 36, 12, 44, 14, 46])
    );
    let leds = &hw["leds"];
    assert_eq!(leds["verified_data_bits"], 864);
    assert_eq!(leds["pin"], "PC6 AF1");
    assert_eq!(leds["timer_reload"], 79);
    assert_eq!(
        leds["id_by_slot"],
        json!([
            6, 7, 11, 9, 10, 8, 27, 26, 25, 24, 23, 22, 21, 20, 16, 17, 18, 19, 15, 14, 13, 12, 31,
            30, 29, 28, 0, 1, 2, 3, 4, 5, 32, 33, 34, 35
        ])
    );
    let startup = &report["isolated_startup_probe"];
    assert_eq!(startup["vector_words_checked"], 48);
    assert_eq!(startup["stack"], "0x20024000");
    assert_eq!(startup["vtor"], "0x08007800");
    assert_eq!(startup["initial_stack_modes"], json!(["MSP", "PSP"]));
    assert_eq!(startup["remaining_sram_unchanged"], true);
    assert_eq!(report["flash_ready"], false);
    Ok(())
}

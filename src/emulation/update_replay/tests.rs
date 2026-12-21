use super::{
    arturia_update::KeyLabUpdate,
    recordings::{Reply, compare},
    replay_update,
    stm32g0_usb::{Profile, UsbPeripheral},
    transfer_model::{download, first_upload},
    usb_dfu::{Dfu, State},
};
use anyhow::Result;

#[test]
fn qualifier_stall_recovers_on_setup_without_latching_dfu_error() -> Result<()> {
    let mut keyboard = KeyLabUpdate::start()?;
    assert_eq!(keyboard.descriptor(0x0600, 10)?, None);
    assert_eq!(keyboard.descriptor(0x0300, 256)?, Some(vec![4, 3, 9, 4]));
    assert_eq!(keyboard.get_state()?, "02");
    assert!(keyboard.first_upload()?);
    assert_eq!(keyboard.descriptor(0x0300, 256)?, Some(vec![4, 3, 9, 4]));
    assert_eq!(keyboard.get_status()?, "0f0000000a00");
    Ok(())
}

#[test]
fn file_model_requires_manifestation_and_keeps_the_measured_state() -> Result<()> {
    use super::boot_paths::BootPath::*;
    let device = KeyLabUpdate::start()?;
    assert!(device.simulate_boot_path(StayInLoader).is_err());
    let (mut device, _) = download(193412)?;
    for (path, expected) in [
        (StayInLoader, Some(Profile::Update)),
        (ApplicationThenReturnToLoader, Some(Profile::Update)),
        (ApplicationReachesNormalUsb, Some(Profile::Normal)),
        (ApplicationStopsBeforeUsb, None),
    ] {
        assert_eq!(device.simulate_boot_path(path)?, expected);
        assert_eq!(device.get_state()?, "07");
    }
    Ok(())
}

#[test]
fn openlab_replays_distinct_archives_and_keeps_missing_images_unknown() -> Result<()> {
    let report = replay_update(None)?;
    let model = &report["openlab_hypothesis"];
    let update = &model["update"];
    assert_eq!(update["attempts"], 10);
    assert_eq!(update["evaluated"], 8);
    assert_eq!(update["agreed"], 8);
    assert_eq!(update["distinct_archives"], 6);
    assert_eq!(update["agreed_without_body_check"], 0);
    assert_eq!(update["unresolved"], serde_json::json!(["0.0.1", "0.0.2"]));
    assert_eq!(model["normal"]["agreed"], 12);
    assert_eq!(model["normal"]["agreed_without_body_check"], 12);
    assert_eq!(model["keylab_control_members"], 17);
    assert_eq!(model["minilab_fixture_controls"], 2);
    for run in model["runs"].as_array().unwrap() {
        if run["missing_original"] == true {
            assert!(run["agrees"].is_null() && run["failed_checks"].is_null());
        } else if run["observed_profile"] == "update" {
            assert_eq!(run["failed_checks"], serde_json::json!(["body_sum"]));
            assert_eq!(run["early_return_also_fits"], true);
        } else {
            assert_eq!(run["failed_checks"], serde_json::json!([]));
        }
    }
    assert!(model["loader_enforcement"].is_null());
    assert!(report["bootloader_rejection"].is_null());
    assert!(report["application_entry"].is_null());
    Ok(())
}

#[test]
fn every_portable_capture_replays_without_a_firmware_file() -> Result<()> {
    let report = replay_update(None)?;
    let summary = &report["summary"];
    assert_eq!(summary["downloads"], 16);
    assert_eq!(summary["modeled_download_statuses"], 61014);
    assert_eq!(summary["mode_requests"], 5);
    assert!(summary["raw_events_compared"].is_null());
    let evidence = &report["validation_evidence"];
    assert_eq!(evidence["equal_length_transfers"]["normal"], 9);
    assert_eq!(evidence["equal_length_transfers"]["update"], 1);
    assert_eq!(
        evidence["assuming_sequential_member"]["subsequent_busy_idle_pairs"],
        59
    );
    assert!(evidence["matching_raw_reply_streams"].is_null());
    assert!(evidence["validation_result"].is_null());
    let transitions = report["transitions"].as_array().unwrap();
    assert_eq!(transitions.len(), 5);
    for (transition, (profile, pairs)) in transitions.iter().zip([
        ("normal", 3023),
        ("update", 3023),
        ("normal", 3023),
        ("update", 89),
        ("normal", 3023),
    ]) {
        assert_eq!(transition["pairs"], pairs);
        assert_eq!(transition["terminal"], "000100000700");
        assert_eq!(transition["timeline"]["observed_profile"], profile);
    }
    assert_eq!(transitions[0]["timeline"]["profile_us"], 964026);
    for inference in [
        "application_entry",
        "processor_reset",
        "bootloader_rejection",
    ] {
        assert!(report.get(inference).unwrap().is_null());
    }
    Ok(())
}

#[test]
fn extra_control_before_reconnect_invalidates_the_observation() -> Result<()> {
    use super::validation_evidence::verify_control_window;
    use serde_json::json;
    let mode = json!({"submitted_us":20,"completed_us":500});
    let mut window = json!({
        "origin_us":100,"limit_us":2000,"overflow":false,"trigger":"manifest",
        "first_control":mode,"app_mode_candidates":[mode],
        "frames":[
            {"offset_us":20,"control_ep0":true,"phase":"submit"},
            {"offset_us":500,"control_ep0":true,"phase":"complete"},
            {"offset_us":900,"control_ep0":true,"phase":"submit"}
        ]
    });
    verify_control_window(&window, &mode, 100, 605)?;
    assert!(verify_control_window(&window, &mode, 101, 605).is_err());
    window["frames"][2]["offset_us"] = json!(550);
    assert!(verify_control_window(&window, &mode, 100, 605).is_err());
    Ok(())
}

#[test]
fn ep0_requires_enumeration_and_clears_stall_on_next_setup() -> Result<()> {
    let mut usb = UsbPeripheral::default();
    assert!(usb.begin_update_setup().is_err());
    usb.connect()?;
    assert!(usb.begin_update_setup().is_err());
    usb.enumerate(Profile::Update)?;
    usb.begin_update_setup()?;
    usb.stall();
    assert!(usb.control_in(&[2]).is_err());
    usb.begin_update_setup()?;
    assert_eq!(usb.control_in(&[2])?, "02");
    assert!(usb.control_in(&[0; 65]).is_err());
    usb.disconnect()?;
    assert!(usb.control_in(&[2]).is_err());
    usb.connect()?;
    usb.enumerate(Profile::Normal)?;
    assert!(usb.begin_update_setup().is_err());
    Ok(())
}

#[test]
fn upload_leaves_a_persistent_dfu_error_after_ep0_recovers() -> Result<()> {
    let mut keyboard = KeyLabUpdate::start()?;
    assert!(keyboard.first_upload()?);
    assert_eq!(keyboard.get_state()?, "0a");
    assert_eq!(keyboard.get_status()?, "0f0000000a00");
    assert!(keyboard.block().is_err());
    assert_eq!(KeyLabUpdate::start()?.get_state()?, "02");
    Ok(())
}

#[test]
fn download_requires_busy_and_idle_before_completion() -> Result<()> {
    let mut dfu = Dfu::default();
    assert!(dfu.finish_download().is_err());
    dfu.queue_block()?;
    assert_eq!(dfu.state(), State::DownloadSync);
    assert!(dfu.queue_block().is_err());
    assert_eq!(dfu.status()?, [0, 0, 0, 0, 4, 0]);
    assert!(dfu.finish_download().is_err());
    assert_eq!(dfu.status()?, [0, 0, 0, 0, 5, 0]);
    dfu.finish_download()?;
    assert_eq!(dfu.state(), State::ManifestSync);
    assert_eq!(dfu.status()?, [0, 1, 0, 0, 7, 0]);
    assert!(dfu.status().is_err());
    Ok(())
}

#[test]
fn partial_final_packet_adds_one_busy_idle_pair() -> Result<()> {
    assert!(download(0).is_err());
    assert_eq!(download(64)?.1.len(), 4);
    assert_eq!(download(65)?.1.len(), 6);
    assert_eq!(download(128)?.1.len(), 6);
    Ok(())
}

#[test]
fn mode_switch_requires_manifestation_and_cannot_repeat() -> Result<()> {
    let mut keyboard = KeyLabUpdate::start()?;
    assert!(keyboard.request_application_mode(20).is_err());
    let (mut keyboard, _) = download(64)?;
    keyboard.request_application_mode(20)?;
    assert!(keyboard.request_application_mode(20).is_err());
    assert!(
        keyboard
            .replay_reconnection(1, 0, 1, 1, Profile::Normal)
            .is_err()
    );
    Ok(())
}

#[test]
fn missing_reordered_or_changed_replies_fail_comparison() -> Result<()> {
    let expected = first_upload()?;
    assert!(compare(&expected, &expected[1..]).is_err());
    let mut altered = first_upload()?;
    altered.swap(1, 2);
    assert!(compare(&expected, &altered).is_err());
    let mut altered = first_upload()?;
    altered[6] = Reply::Status("000000000200".into());
    assert!(compare(&expected, &altered).is_err());
    Ok(())
}

#[test]
fn requested_local_logs_must_be_present() {
    assert!(replay_update(Some(std::path::Path::new("tests/fixtures"))).is_err());
}

#[test]
fn changing_observation_does_not_change_the_simulated_paths() -> Result<()> {
    let run = |profile| -> Result<serde_json::Value> {
        let (mut keyboard, _) = download(64)?;
        keyboard.request_application_mode(20)?;
        let port = keyboard.replay_reconnection(500, 100, 300, 501, profile)?;
        Ok(serde_json::to_value(port.candidate_paths)?)
    };
    let update = run(Profile::Update)?;
    let normal = run(Profile::Normal)?;
    let mut compatible = Vec::new();
    for (candidate, control) in update
        .as_array()
        .unwrap()
        .iter()
        .zip(normal.as_array().unwrap())
    {
        assert_eq!(candidate["steps"], control["steps"]);
        assert_eq!(candidate["predicted_usb"], control["predicted_usb"]);
        if candidate["consistent_with_profile"] == true {
            compatible.push(candidate["path"].as_str().unwrap());
            assert_eq!(control["consistent_with_profile"], false);
        }
    }
    assert_eq!(
        compatible,
        ["stay_in_loader", "application_then_return_to_loader"]
    );
    Ok(())
}

#[test]
fn controls_refute_a_session_only_explanation_and_a_transfer_summary_rule() -> Result<()> {
    let report = replay_update(None)?;
    let controls = &report["boot_controls"];
    assert_eq!(
        controls["logo_pair"]["counterexample_to_summary_determining_profile"],
        true
    );
    assert_eq!(
        controls["rf05"]["counterexample_to_update_lasting_only_one_session"],
        true
    );
    let comparison = &report["detach_comparison"];
    assert_eq!(comparison["normal"]["samples"], 4);
    assert_eq!(comparison["update"]["samples"], 3);
    assert_eq!(comparison["logo_pair"][0]["distance_us"]["update"], 0);
    assert_eq!(comparison["logo_pair"][1]["distance_us"]["normal"], 43);
    assert_eq!(comparison["logo_pair"][1]["inside_either_range"], false);
    Ok(())
}

use super::*;

#[test]
fn silent_boot_and_usb_only_failures_are_distinguishable_in_the_model() -> Result<()> {
    let guest = CustomFirmware::power_on()?;
    let attached = cfg!(feature = "private-usb-test");
    let fixed_page = option_env!("RF_BANK_DISPLAY") == Some("1");
    for warm in [false, true] {
        for (scenario, expected_code) in [
            (Scenario::Nominal, Some(0)),
            (Scenario::DisplayClockTimeout, Some(1)),
            (Scenario::SpiTransmitTimeout, Some(2)),
            (Scenario::SpiReceiveTimeout, Some(3)),
            (Scenario::SpiBusyTimeout, Some(4)),
            (Scenario::StopAtFlashSizeRead, None),
            (Scenario::UsbClockTimeout, None),
            (Scenario::BothClocksTimeout, None),
        ] {
            let run = run(IMAGE, guest.display(), scenario, warm)?;
            let waiting = matches!(
                scenario,
                Scenario::Nominal | Scenario::UsbClockTimeout | Scenario::StopAtFlashSizeRead
            );
            assert_eq!(run.waiting_frame_matched, waiting);
            assert_eq!(run.reached_idle, scenario != Scenario::StopAtFlashSizeRead);
            assert_eq!(
                run.additional_frame.is_some(),
                fixed_page && waiting && run.reached_idle
            );
            assert_eq!(run.ep0_panel_status, expected_code.filter(|_| attached));
            assert_eq!(run.dplus_enabled, attached && expected_code.is_some());
            assert_eq!(
                run.events.iter().any(|event| event.stage == "usb_core"),
                expected_code.is_some()
            );
            assert_eq!(
                run.events
                    .iter()
                    .any(|event| event.stage == "dplus_requested"),
                run.dplus_enabled
            );
        }
    }
    Ok(())
}

#[test]
fn trial_identification_uses_the_payload_and_ignores_filenames() -> Result<()> {
    let trial = trial_match("f98cc76b15a0cd54181666bc29433146ef4228ff46ec858ebf80ac07fae08cba")?;
    assert_eq!(trial.as_deref(), Some("0.0.2"));
    assert_eq!(trial_match("0.0.2")?, None);
    Ok(())
}

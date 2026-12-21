//! Candidate histories for one application-mode request. These are abstract
//! experiments, not claims about the code present in the missing loader region.
use super::stm32g0_usb::{Profile, UsbPeripheral};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum BootPath {
    StayInLoader,
    ApplicationThenReturnToLoader,
    ApplicationReachesNormalUsb,
    ApplicationStopsBeforeUsb,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Step {
    SelectBootPath,
    EnterApplication,
    ReturnToLoader,
    EnumerateUpdate,
    EnumerateNormal,
    RemainDetached,
}

impl BootPath {
    pub fn steps(self) -> &'static [Step] {
        use Step::*;
        match self {
            Self::StayInLoader => &[SelectBootPath, EnumerateUpdate],
            Self::ApplicationThenReturnToLoader => &[
                SelectBootPath,
                EnterApplication,
                ReturnToLoader,
                EnumerateUpdate,
            ],
            Self::ApplicationReachesNormalUsb => {
                &[SelectBootPath, EnterApplication, EnumerateNormal]
            }
            Self::ApplicationStopsBeforeUsb => &[SelectBootPath, EnterApplication, RemainDetached],
        }
    }

    pub(super) fn simulate(
        self,
        mut usb: UsbPeripheral,
        detached_us: u64,
        enumeration_us: u64,
    ) -> Result<Option<Profile>> {
        for step in self.steps() {
            let profile = match step {
                Step::EnumerateNormal => Profile::Normal,
                Step::EnumerateUpdate => Profile::Update,
                Step::SelectBootPath
                | Step::EnterApplication
                | Step::ReturnToLoader
                | Step::RemainDetached => continue,
            };
            // Use the same measured timing for every enumerating branch.
            usb.advance(detached_us)?;
            usb.connect()?;
            usb.advance(enumeration_us)?;
            usb.enumerate(profile)?;
        }
        Ok(usb.profile())
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Candidate {
    path: BootPath,
    steps: &'static [Step],
    predicted_usb: Option<Profile>,
    pub consistent_with_profile: bool,
}

pub(super) fn compare_paths(
    usb: &UsbPeripheral,
    detached_us: u64,
    enumeration_us: u64,
    observed: Profile,
) -> Result<Vec<Candidate>> {
    use BootPath::*;
    [
        StayInLoader,
        ApplicationThenReturnToLoader,
        ApplicationReachesNormalUsb,
        ApplicationStopsBeforeUsb,
    ]
    .into_iter()
    .map(|path| {
        let predicted_usb = path.simulate(usb.clone(), detached_us, enumeration_us)?;
        Ok(Candidate {
            path,
            steps: path.steps(),
            predicted_usb,
            consistent_with_profile: predicted_usb == Some(observed),
        })
    })
    .collect()
}

/// Test two explanations using records from different experiments. No timer
/// or inferred CPU state participates in either comparison.
pub(super) fn check_controls(transitions: &[Value], rf05: &Value) -> Result<Value> {
    let find = |name: &str| {
        transitions
            .iter()
            .find(|row| row["label"] == name)
            .with_context(|| format!("Missing {name} control"))
    };
    let logo = find("logo-trial")?;
    let recovery = find("logo-recovery")?;
    // Both rows have already passed mode request validation. The historical
    // logs contain replies, not the bytes received or stored by the keyboard.
    let same_summary = ["bytes", "pairs", "terminal"]
        .iter()
        .all(|key| logo[*key] == recovery[*key]);
    let different_profiles =
        logo["timeline"]["observed_profile"] != recovery["timeline"]["observed_profile"];
    let verified: Vec<Profile> = rf05["hub_events"]
        .as_array()
        .context("Missing RF05 port trace")?
        .iter()
        .filter(|event| event["event"] == "verified")
        .map(|event| serde_json::from_value(event["stage"].clone()))
        .collect::<serde_json::Result<_>>()?;
    let [
        initial,
        manual,
        after_install,
        after_restart,
        after_recovery,
    ] = verified.as_slice()
    else {
        anyhow::bail!("Incomplete RF05 power-cycle evidence")
    };
    ensure!(
        *initial == Profile::Normal
            && *manual == Profile::Update
            && *after_recovery == Profile::Normal,
        "Unexpected RF05 controls"
    );
    ensure!(
        rf05["diagnostic_mode_after_transfer"] == json!(after_install)
            && rf05["mode_after_button_free_restart"] == json!(after_restart),
        "RF05 power cycle differs from the verified hub trace"
    );
    Ok(json!({
        "logo_pair":{
            "same_length_status_summary_and_completed_request":same_summary,
            "different_profiles":different_profiles,
            "counterexample_to_summary_determining_profile":same_summary && different_profiles
        },
        "rf05":{
            "after_install":after_install,"button_free_restart":after_restart,
            "after_recovery":after_recovery,
            "counterexample_to_update_lasting_only_one_session":
                *after_install == Profile::Update && *after_restart == Profile::Update
        }
    }))
}

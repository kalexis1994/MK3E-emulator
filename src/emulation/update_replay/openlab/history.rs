//! Associate downloads with local references by trial identity, never by outcome or timing.
use super::{
    archives::{Archive, read_members},
    member::{HEADER, Member},
};
use crate::emulation::update_replay::stm32g0_usb::Profile;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

pub(super) struct Attempt {
    pub label: String,
    pub reference: String,
    pub observed: Profile,
    pub evidence: &'static str,
}

fn trial_key(label: &str) -> Result<&'static str> {
    Ok(match label {
        "stock-2" | "official" => "1.2.1",
        label if label.ends_with("-recovery") => "1.2.1",
        "0.0.4" => "gpio-display-004",
        "0.0.5" | "rf05-repeat-trial" => "usb-entry-005",
        "0.0.7" => "port-pulse-007",
        "0.0.8" | "rf08-repeat-diagnostic" => "entry-delay-008",
        "logo-trial" => "logo-trial-61",
        _ => bail!("Unmapped transfer {label}"),
    })
}

pub(super) fn recorded(row: &Value, catalog: &BTreeMap<String, Archive>) -> Result<Attempt> {
    let label = row["label"]
        .as_str()
        .context("Missing transfer identifier")?;
    let reference = trial_key(label)?;
    let image = catalog
        .get(reference)
        .context("Missing reference")?
        .keylab()?;
    ensure!(
        row["bytes"] == image.application_bytes + HEADER,
        "{label} length mismatch"
    );
    let profile = row
        .get("observed_profile")
        .unwrap_or(&row["timeline"]["observed_profile"]);
    Ok(Attempt {
        label: label.into(),
        reference: reference.into(),
        observed: serde_json::from_value(profile.clone())?,
        evidence: "dfu_replay",
    })
}

pub(super) fn display_trials(
    trials: &Value,
    root: Option<&Path>,
    catalog: &mut BTreeMap<String, Archive>,
) -> Result<Vec<Attempt>> {
    let mut attempts = Vec::new();
    for (version, folder) in [
        ("0.0.1", "bank-display"),
        ("0.0.2", "bank-display-candidate"),
    ] {
        let trial = &trials[version];
        let name = trial["package"]
            .as_str()
            .context("Missing display archive name")?;
        let digest = trial["sha256"]
            .as_str()
            .context("Missing display archive digest")?;
        if let Some(path) = root
            .map(|r| r.join(folder).join(name))
            .filter(|p| p.is_file())
        {
            let members: Vec<Member> = read_members(&path, digest)?;
            let archive = Archive {
                archive_sha256: digest.into(),
                archive_name: name.into(),
                members,
            };
            ensure!(
                trial["application_bytes"] == archive.keylab()?.application_bytes,
                "Wrong display size"
            );
            catalog.insert(version.to_owned(), archive);
        }
        for (kind, reference, label) in [
            ("diagnostic", version, version.to_owned()),
            ("recovery", "1.2.1", format!("{version}-recovery")),
        ] {
            let row = &trial[kind];
            let observed = serde_json::from_value(row["separately_observed_usb_mode"].clone())?;
            attempts.push(Attempt {
                label,
                reference: reference.into(),
                observed,
                evidence: "display_trial_summary",
            });
        }
    }
    Ok(attempts)
}

pub(super) fn pad_trial(
    record: &Value,
    catalog: &BTreeMap<String, Archive>,
) -> Result<[Attempt; 2]> {
    let profiles: Vec<Profile> = record["events"]
        .as_array()
        .context("Missing port events")?
        .iter()
        .filter(|r| r["event"] == "verified")
        .map(|r| serde_json::from_value(r["stage"].clone()))
        .collect::<Result<_, _>>()?;
    ensure!(
        profiles.len() == 4
            && profiles[0..2] == [Profile::Normal, Profile::Update]
            && record["dfu_replies_captured"] == false
            && record["package_sha256"] == catalog["entry-signal-003"].archive_sha256
            && record["recovery_sha256"] == catalog["1.2.1"].archive_sha256,
        "Unverified RF03 history"
    );
    Ok([
        Attempt {
            label: "0.0.3".into(),
            reference: "entry-signal-003".into(),
            observed: profiles[2],
            evidence: "port_only",
        },
        Attempt {
            label: "0.0.3-recovery".into(),
            reference: "1.2.1".into(),
            observed: profiles[3],
            evidence: "port_only",
        },
    ])
}

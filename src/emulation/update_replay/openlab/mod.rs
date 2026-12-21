//! Counterfactual file validation. Preserve the measured profile and the actual boot ambiguity.
mod archives;
mod history;
mod member;

pub(crate) fn check_logo_member(bytes: &[u8]) -> Result<()> {
    let image = member::Member::read(bytes)?;
    ensure!(
        image.product == 652 && image.failures()?.is_empty(),
        "RF TEST member failed the OpenLab model"
    );
    Ok(())
}

use super::{boot_paths::BootPath, stm32g0_usb::Profile, transfer_model};
use anyhow::{Context, Result, ensure};
use archives::Archive;
use history::Attempt;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[cfg(test)]
#[test]
fn changing_the_observed_profile_can_falsify_the_same_prediction() -> Result<()> {
    let catalog: Catalog = serde_json::from_value(fixture!("arturia-member-checks"))?;
    let mut attempt = Attempt {
        label: "logo-trial".into(),
        reference: "logo-trial-61".into(),
        observed: Profile::Update,
        evidence: "test",
    };
    let archive = catalog.trials.get(&attempt.reference);
    let original = comparison(&attempt, archive)?;
    attempt.observed = Profile::Normal;
    let counterexample = comparison(&attempt, archive)?;
    assert_eq!(original["predict_update"], counterexample["predict_update"]);
    assert_eq!(original["agrees"], true);
    assert_eq!(counterexample["agrees"], false);
    Ok(())
}

#[derive(Deserialize)]
struct Catalog {
    keylab: BTreeMap<String, Archive>,
    trials: BTreeMap<String, Archive>,
    minilab: Archive,
}

fn check_references(catalog: &Catalog, root: Option<&Path>) -> Result<usize> {
    let mut controls = 0;
    for (name, archive) in catalog.keylab.iter().chain(&catalog.trials) {
        if let Some(root) = root {
            let folder = if catalog.keylab.contains_key(name) {
                "stock-history"
            } else {
                name
            };
            archive.verify(&root.join(folder))?;
        }
        for member in &archive.members {
            if catalog.keylab.contains_key(name) || member.product != 652 {
                ensure!(member.failures()?.is_empty(), "Control failed in {name}");
                controls += 1;
            }
        }
    }
    for member in &catalog.minilab.members {
        ensure!(member.failures()?.is_empty(), "MiniLab control failed");
    }
    Ok(controls)
}

fn comparison(attempt: &Attempt, archive: Option<&Archive>) -> Result<Value> {
    let failures = archive.map(|a| a.keylab()?.failures()).transpose()?;
    let mut model = None;
    let mut reduced = None;
    let mut early_return = None;
    if let (Some(source), Some(errors)) = (archive, &failures) {
        let image = source.keylab()?;
        let (device, _) = transfer_model::download(member::HEADER + image.application_bytes)?;
        // A passing file permits handoff. Only predict Update on a failed check.
        // Diagnostics without a normal MIDI interface need not enumerate after handoff.
        let gate = |reject| -> Result<bool> {
            let branch = if reject {
                BootPath::StayInLoader
            } else if matches!(attempt.reference.as_str(), "1.2.1" | "logo-trial-61") {
                BootPath::ApplicationReachesNormalUsb
            } else {
                BootPath::ApplicationStopsBeforeUsb
            };
            Ok(device.simulate_boot_path(branch)? == Some(Profile::Update))
        };
        model = Some(gate(!errors.is_empty())?);
        reduced = Some(gate(errors.iter().any(|name| *name != "body_sum"))?);
        early_return = device.simulate_boot_path(BootPath::ApplicationThenReturnToLoader)?;
    }
    let observed_update = attempt.observed == Profile::Update;
    Ok(json!({
        "label":attempt.label, "reference":attempt.reference, "evidence":attempt.evidence,
        "observed_profile":attempt.observed, "failed_checks":failures,
        "archive_sha256":archive.map(|a| &a.archive_sha256),
        "predict_update":model, "agrees":model.map(|p| p == observed_update),
        "predict_update_without_body_check":reduced, "agrees_without_body_check":reduced.map(|p| p == observed_update),
        "early_return_also_fits":early_return.map(|p| p == attempt.observed),
        "missing_original":archive.is_none()
    }))
}

fn summarize(rows: &[Value], profile: &str) -> Value {
    let selected: Vec<_> = rows
        .iter()
        .filter(|r| r["observed_profile"] == profile)
        .collect();
    let evaluated: Vec<_> = selected
        .iter()
        .filter(|r| r["agrees"].is_boolean())
        .collect();
    let images: BTreeSet<_> = evaluated
        .iter()
        .filter_map(|r| r["archive_sha256"].as_str())
        .collect();
    json!({
        "attempts":selected.len(), "evaluated":evaluated.len(), "distinct_archives":images.len(),
        "agreed":evaluated.iter().filter(|r| r["agrees"] == true).count(),
        "contradicted":evaluated.iter().filter(|r| r["agrees"] == false).count(),
        "agreed_without_body_check":evaluated.iter().filter(|r| r["agrees_without_body_check"] == true).count(),
        "unresolved":selected.iter().filter(|r| r["missing_original"] == true).map(|r| &r["label"]).collect::<Vec<_>>()
    })
}

pub(super) fn evaluate(
    endings: &[Value],
    transitions: &[Value],
    root: Option<&Path>,
) -> Result<Value> {
    let catalog: Catalog = serde_json::from_value(fixture!("arturia-member-checks"))?;
    let controls = check_references(&catalog, root)?;
    let mut sources = catalog.keylab;
    sources.extend(catalog.trials);
    let mut attempts = endings
        .iter()
        .chain(transitions)
        .map(|r| history::recorded(r, &sources))
        .collect::<Result<Vec<_>>>()?;
    attempts.extend(history::display_trials(
        &fixture!("display-trials"),
        root,
        &mut sources,
    )?);
    attempts.extend(history::pad_trial(
        &fixture!("entry-signal-trial"),
        &sources,
    )?);
    let mut labels = BTreeSet::new();
    let mut rows = Vec::new();
    for attempt in &attempts {
        ensure!(labels.insert(&attempt.label), "Repeated trial label");
        let archive = sources.get(&attempt.reference);
        if !matches!(attempt.label.as_str(), "0.0.1" | "0.0.2") {
            archive.context("Missing required reference")?;
        }
        rows.push(comparison(attempt, archive)?);
    }
    Ok(json!({
        "basis": if root.is_some() { "keylab_archives_and_portable_facts" } else { "portable_member_facts" },
        "assumption":"Failed checks keep Update active. The baseline excludes a return to the loader after handoff.",
        "keylab_control_members":controls, "minilab_fixture_controls":catalog.minilab.members.len(),
        "update":summarize(&rows,"update"), "normal":summarize(&rows,"normal"), "runs":rows,
        "outbound_content_verified":false, "loader_enforcement":null, "application_entry":null
    }))
}

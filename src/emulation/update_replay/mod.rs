//! Offline USB replay and an independent file validation hypothesis. No device or loader ROM.
mod arturia_update;
mod boot_paths;
mod profile_timing;
mod public_descriptors;
mod recordings;
mod repeat_transfers;
mod stm32g0_usb;
#[cfg(test)]
mod tests;
mod transfer_model;
mod usb_dfu;
mod validation_evidence;

use anyhow::{Context, Result, ensure};
use recordings::{Recordings, Reply};
use serde_json::{Value, json};
use std::path::Path;
use transfer_model::{ModeRequest, PortTiming};

macro_rules! fixture {
    ($name:literal) => {
        serde_json::from_str::<Value>(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/",
            $name,
            ".json"
        )))?
    };
}

mod openlab;
pub(crate) use openlab::check_logo_member;

fn verify_reads(logs: Option<&Recordings>) -> Result<(usize, usize)> {
    let idle = fixture!("dfu-early-status");
    let upload = fixture!("dfu-upload-probe");
    let idle_model = transfer_model::idle_checks(5)?;
    let upload_model = transfer_model::first_upload()?;
    for (model, events, hash) in [
        (
            &idle_model,
            &idle["replies_after_profile"],
            &idle["status_sha256"],
        ),
        (&upload_model, &upload["events"], &upload["trace_sha256"]),
    ] {
        recordings::compare(
            model,
            &Reply::recorded(events.as_array().context("Missing read events")?)?,
        )?;
        if let Some(logs) = logs {
            logs.verify(hash.as_str().context("Missing read digest")?, model, None)?;
        }
    }
    Ok((idle_model.len(), upload_model.len()))
}

fn status_hex(reply: &Reply) -> Result<&str> {
    match reply {
        Reply::Status(hex) => Ok(hex),
        _ => anyhow::bail!("Expected GETSTATUS"),
    }
}

fn historical_endings(logs: Option<&Recordings>) -> Result<Vec<Value>> {
    let captures = fixture!("dfu-transfer-endings");
    let stock = fixture!("stock-ucx-1.2.1");
    let official = stock["reference_application_bytes"]
        .as_u64()
        .context("Missing stock size")?;
    let diagnostics = [
        fixture!("gpio-display-trial"),
        fixture!("usb-entry-trial"),
        fixture!("port-pulse-trial"),
        fixture!("entry-delay-trial"),
    ];
    let mut reports = Vec::new();
    let mut statuses = 0;
    for row in captures["transfers"]
        .as_array()
        .context("Missing transfers")?
    {
        let label = row["label"].as_str().context("Missing label")?;
        let payload = if label == "stock-2" || label.ends_with("-recovery") {
            official
        } else {
            let trial = diagnostics
                .iter()
                .find(|trial| trial["package"]["version"] == label)
                .context("Missing diagnostic package")?;
            trial["package"]["application_bytes"]
                .as_u64()
                .context("Missing application length")?
        };
        // The historical member lengths include the 64-byte package prefix.
        let bytes = usize::try_from(payload)? + 64;
        let (_, replies) = transfer_model::download(bytes)?;
        let pairs = (replies.len() - 2) / 2;
        let ending = replies[replies.len() - 3..]
            .iter()
            .map(status_hex)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            row["pairs"] == pairs && row["last_replies"] == json!(ending),
            "{label}: count or DFU ending mismatch"
        );
        if let Some(logs) = logs {
            logs.verify(
                row["sha256"].as_str().context("Missing digest")?,
                &replies,
                None,
            )
            .with_context(|| format!("Transfer {label}"))?;
        }
        statuses += replies.len() - 1;
        let profile: stm32g0_usb::Profile = serde_json::from_value(row["profile"].clone())?;
        reports.push(
            json!({"label":label,"bytes":bytes,"pairs":pairs,"ending":ending,
            "observed_profile":profile,"status_sha256":row["sha256"]}),
        );
    }
    ensure!(
        reports.len() == 9 && captures["comparison"]["getstatus_count"] == statuses,
        "Incomplete historical coverage"
    );
    Ok(reports)
}

fn paired_transition(
    label: &str,
    transfer: &Value,
    request: &Value,
    byte_count: &Value,
    measured_duration: &Value,
    logs: Option<&Recordings>,
) -> Result<Value> {
    let bytes = byte_count.as_u64().context("Missing transfer size")?;
    let (keyboard, replies) = transfer_model::download(usize::try_from(bytes)?)?;
    let pairs = (replies.len() - 2) / 2;
    let terminal = status_hex(replies.last().context("Missing terminal status")?)?;
    let last = transfer
        .get("terminal_reply")
        .unwrap_or(&transfer["final_status"]);
    ensure!(
        transfer["pairs"] == pairs && transfer["dfu_replies"] == replies.len() && last == terminal,
        "{label}: transfer length or terminal status mismatch"
    );
    let mode: ModeRequest = serde_json::from_value(request.clone())?;
    let port: PortTiming = serde_json::from_value(transfer["timing"].clone())?;
    let timeline = mode.replay(keyboard, port)?;
    ensure!(
        measured_duration == timeline.mode_request_duration_us,
        "{label}: duration mismatch"
    );
    if let Some(expected) = transfer.get("manifest_to_profile_us") {
        ensure!(
            expected == timeline.profile_us,
            "{label}: profile time mismatch"
        );
    }
    if let Some(logs) = logs {
        logs.verify(
            transfer["hashes"][1]
                .as_str()
                .context("Missing status digest")?,
            &replies,
            Some((request, timeline.reconnect_us)),
        )
        .with_context(|| format!("Transition {label}"))?;
    }
    Ok(
        json!({"label":label,"bytes":bytes,"pairs":pairs,"terminal":terminal,
        "status_sha256":transfer["hashes"][1],"timeline":timeline}),
    )
}

pub fn replay_update(captures: Option<&Path>) -> Result<Value> {
    replay_update_with_archives(captures, None)
}

pub fn replay_update_with_archives(
    captures: Option<&Path>,
    archives: Option<&Path>,
) -> Result<Value> {
    let logs = captures.map(Recordings::index).transpose()?;
    let logs = logs.as_ref();
    let profile = fixture!("physical-update-usb");
    let descriptor_reads = public_descriptors::verify(
        &profile,
        &fixture!("dfu-public-reads"),
        &fixture!("usb-string-labels"),
    )?;
    let (idle_count, upload_count) = verify_reads(logs)?;
    let enumeration = public_descriptors::verify_enumeration(&fixture!("boot-enumeration"))?;
    let mut endings = historical_endings(logs)?;
    let official = fixture!("official-update-timeline");
    let usb = &official["usb"];
    let mut transitions = vec![paired_transition(
        "official",
        &usb["transfer"],
        &usb["first_control"],
        &official["mcc"]["progress"]["total_bytes"],
        &usb["comparison"]["request_duration_us"],
        logs,
    )?];
    let logo = fixture!("logo-trial");
    let profile_comparison =
        profile_timing::compare_logo_pair(&fixture!("usb-reconnect-phases"), &logo)?;
    for key in ["trial", "recovery"] {
        let session = &logo[key];
        transitions.push(paired_transition(
            &format!("logo-{key}"),
            session,
            &session["mode_request"],
            &logo["mcc"][key]["total_bytes"],
            &session["duration_us"],
            logs,
        )?);
    }
    let rf05 = fixture!("usb-entry-repeat");
    let stock_size = &official["mcc"]["progress"]["total_bytes"];
    endings.extend(repeat_transfers::rf08(
        &fixture!("entry-delay-activity"),
        &fixture!("entry-delay-trial"),
        stock_size,
        logs,
    )?);
    transitions.extend(repeat_transfers::rf05(
        &rf05,
        &fixture!("usb-entry-trial"),
        stock_size,
        logs,
    )?);
    let downloads = endings.len() + transitions.len();
    let controls = boot_paths::check_controls(&transitions, &fixture!("usb-entry-trial"))?;
    let validation = validation_evidence::compare(
        &fixture!("logo-transfer-comparison"),
        &endings,
        &transitions,
        logs.is_some(),
    )?;
    let candidate = openlab::evaluate(&endings, &transitions, archives)?;
    let mut status_count = 0;
    for report in endings.iter().chain(&transitions) {
        status_count += report["pairs"].as_u64().context("Missing pair count")? * 2 + 1;
    }
    // Every transfer starts with a GETSTATE in addition to its status replies.
    let raw_events = logs.map(|_| status_count + (downloads + idle_count + upload_count) as u64);
    Ok(json!({
        "source": if logs.is_some() {"fixtures_and_status_logs"} else {"portable_fixtures"},
        "summary": {"downloads":downloads,"mode_requests":transitions.len(),
            "openlab_update":candidate["update"], "openlab_normal":candidate["normal"],
            "modeled_download_statuses":status_count,"idle_reads":idle_count,"upload_probe_events":upload_count,
            "raw_events_compared": raw_events, "public_string_reads":descriptor_reads},
        "historical_endings":endings,"transitions":transitions,
        "boot_controls":controls,"detach_comparison":profile_comparison,
        "manual_enumeration":enumeration,
        "validation_evidence":validation,
        "openlab_hypothesis":candidate,
        "timing_and_profiles":"observed_inputs","bootloader_binary_executed":false,
        "application_entry":null,"bootloader_rejection":null,"processor_reset":null
    }))
}

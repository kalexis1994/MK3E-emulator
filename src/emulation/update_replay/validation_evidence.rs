//! Compare externally visible status and control traffic without inferring flash contents.
use super::arturia_update::BLOCK_BYTES;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::collections::HashSet;

/// Stop at port reconnect, well before descriptor recognition. The capture
/// filters one address and cannot rule out activity at other addresses.
pub(super) fn verify_control_window(
    window: &Value,
    mode: &Value,
    origin: u64,
    reconnect_us: u64,
) -> Result<()> {
    ensure!(
        window["trigger"] == "manifest"
            && window["origin_us"] == origin
            && window["overflow"] == false
            && window["first_control"] == *mode
            && window["app_mode_candidates"] == json!([mode]),
        "Unverified mode request"
    );
    let frames = window["frames"]
        .as_array()
        .context("Missing USB activity")?;
    let limit = window["limit_us"]
        .as_u64()
        .context("Missing capture limit")?;
    ensure!(
        limit >= reconnect_us && frames.len() >= 3,
        "Incomplete USB activity"
    );
    let mut previous = 0;
    for (i, frame) in frames.iter().enumerate() {
        let time = frame["offset_us"]
            .as_u64()
            .context("Missing USB timestamp")?;
        ensure!(time >= previous && time <= limit, "Unordered USB activity");
        previous = time;
        if i < 2 {
            let (phase, timestamp) = if i == 0 {
                ("submit", "submitted_us")
            } else {
                ("complete", "completed_us")
            };
            ensure!(
                time < reconnect_us
                    && frame["control_ep0"] == true
                    && frame["phase"] == phase
                    && mode[timestamp] == time,
                "Unmatched mode frame"
            );
        } else {
            ensure!(
                time >= reconnect_us,
                "Additional activity before port reconnection"
            );
        }
    }
    Ok(())
}

pub(super) fn compare(
    evidence: &Value,
    endings: &[Value],
    transitions: &[Value],
    raw: bool,
) -> Result<Value> {
    let layout = &evidence["layout"];
    let bytes = layout["member_bytes"]
        .as_u64()
        .context("Missing member size")?;
    let pairs = bytes.div_ceil(BLOCK_BYTES as u64);
    let controls = evidence["captures"]
        .as_object()
        .context("Missing equal-length controls")?;
    let mut distinct = HashSet::new();
    let mut normal = 0;
    let mut update = 0;
    for row in endings
        .iter()
        .chain(transitions)
        .filter(|r| r["bytes"] == bytes)
    {
        let label = row["label"].as_str().context("Missing run name")?;
        let capture = controls.get(label).context("Missing control")?;
        let profile = row
            .get("observed_profile")
            .unwrap_or(&row["timeline"]["observed_profile"]);
        let source = row["status_sha256"]
            .as_str()
            .context("Missing status source")?;
        ensure!(
            capture["profile"] == *profile
                && capture["status_sha256"] == source
                && distinct.insert(source)
                && row["pairs"] == pairs,
            "Mismatched control {label}"
        );
        match profile.as_str() {
            Some("normal") => normal += 1,
            Some("update") if label == "logo-trial" => update += 1,
            _ => anyhow::bail!("Unexpected profile in {label}"),
        }
    }
    ensure!(
        normal == 9
            && update == 1
            && distinct.len() == controls.len()
            && layout["pairs"] == pairs
            && evidence["matching_replies_per_transfer"] == 2 * pairs + 2,
        "Incomplete comparison"
    );
    let changed = layout["changed_blocks"]
        .as_array()
        .context("Missing logo blocks")?;
    let mut last = 0;
    let mut differences = 0;
    for block in changed {
        let ordinal = block["ordinal"].as_u64().context("Missing block number")?;
        let count = block["changed_bytes"]
            .as_u64()
            .context("Missing difference count")?;
        ensure!(
            ordinal > last && ordinal <= pairs && (1..=BLOCK_BYTES as u64).contains(&count),
            "Invalid changed block"
        );
        last = ordinal;
        differences += count;
    }
    ensure!(
        differences == 99 && last < pairs && evidence["following_pairs"] == pairs - last,
        "Invalid logo span"
    );
    Ok(json!({
        "equal_length_transfers":{"normal":normal,"update":update,"dfu_replies_per_transfer":2*pairs+2},
        "assuming_sequential_member":{"changed_blocks":changed,"subsequent_busy_idle_pairs":pairs-last},
        "matching_raw_reply_streams":raw.then_some(distinct.len()),
        "windows_with_only_mode_request_before_reconnect":raw.then_some(transitions.len()),
        "outbound_member_order_verified":false, "validation_stage":null, "validation_result":null
    }))
}

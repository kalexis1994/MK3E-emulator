//! Only the RF05 repeat records the identity of the mode request.
use super::{Recordings, paired_transition, status_hex, transfer_model};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

fn member_bytes(trial: &Value) -> Result<Value> {
    let size = trial["package"]["application_bytes"]
        .as_u64()
        .context("Missing diagnostic size")?;
    Ok(json!(size.checked_add(64).context("Member size overflow")?))
}

pub(super) fn rf08(
    repeat: &Value,
    original: &Value,
    stock_size: &Value,
    logs: Option<&Recordings>,
) -> Result<Vec<Value>> {
    let trial_size = member_bytes(original)?;
    let mut rows = Vec::new();
    for (key, size) in [("diagnostic", &trial_size), ("recovery", stock_size)] {
        let transfer = &repeat[key]["transfer"];
        let bytes = usize::try_from(size.as_u64().context("Missing member size")?)?;
        let (_, replies) = transfer_model::download(bytes)?;
        let pairs = (replies.len() - 2) / 2;
        let ending = replies[replies.len() - 3..]
            .iter()
            .map(status_hex)
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            transfer["initial_states"] == json!([2])
                && transfer["pairs"] == pairs
                && transfer["dfu_replies"] == replies.len()
                && transfer["terminal_reply"] == ending[2],
            "RF08 repeat {key} differs"
        );
        if let Some(logs) = logs {
            logs.verify(
                transfer["hashes"][1]
                    .as_str()
                    .context("Missing RF08 trace")?,
                &replies,
                None,
            )?;
        }
        rows.push(
            json!({"label": format!("rf08-repeat-{key}"), "bytes":bytes, "pairs":pairs,
            "ending":ending, "observed_profile":transfer["timing"]["stage"],
            "status_sha256":transfer["hashes"][1]}),
        );
    }
    Ok(rows)
}

pub(super) fn rf05(
    repeat: &Value,
    original: &Value,
    stock_size: &Value,
    logs: Option<&Recordings>,
) -> Result<Vec<Value>> {
    ensure!(
        repeat["package_sha256"] == original["package"]["sha256"],
        "Different RF05 package"
    );
    let trial_size = member_bytes(original)?;
    let mut rows = Vec::new();
    for (key, size) in [("trial", &trial_size), ("recovery", stock_size)] {
        let session = &repeat[key];
        rows.push(paired_transition(
            &format!("rf05-repeat-{key}"),
            session,
            &session["mode_request"],
            size,
            &session["controls"]["mode_duration_us"],
            logs,
        )?);
    }
    Ok(rows)
}

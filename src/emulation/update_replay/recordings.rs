//! Read only the sanitized status log format. A missing or changed requested trace is an error.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fs, path::Path};

#[derive(Debug, PartialEq)]
pub(super) enum Reply {
    State(String),
    Status(String),
    UploadStall,
}

impl Reply {
    pub fn recorded(events: &[Value]) -> Result<Vec<Self>> {
        let mut replies = Vec::new();
        for row in events {
            let data = || {
                row["reply_hex"]
                    .as_str()
                    .context("Missing reply bytes")
                    .map(str::to_owned)
            };
            match row["event"].as_str().context("Missing event name")? {
                "GETSTATE" => replies.push(Self::State(data()?)),
                "GETSTATUS" => replies.push(Self::Status(data()?)),
                "DFU_UPLOAD" => {
                    ensure!(
                        row["block"] == 0
                            && row["requested"] == 64
                            && row["returned"] == 0
                            && row["usb_status"] == "0xc0000004",
                        "Unexpected upload result"
                    );
                    replies.push(Self::UploadStall);
                }
                "starting" | "listening" | "calibrated" | "language" | "stopped" => (),
                other => bail!("Unexpected trace event {other}"),
            }
        }
        Ok(replies)
    }
}

pub(super) fn compare(predicted: &[Reply], observed: &[Reply]) -> Result<()> {
    ensure!(
        predicted.len() == observed.len(),
        "Expected {} replies, found {}",
        predicted.len(),
        observed.len()
    );
    for (index, (model, capture)) in predicted.iter().zip(observed).enumerate() {
        ensure!(
            model == capture,
            "Reply {index}: model {model:?}, capture {capture:?}"
        );
    }
    Ok(())
}

pub(super) struct Recordings {
    files: HashMap<String, std::path::PathBuf>,
}

impl Recordings {
    pub fn index(root: &Path) -> Result<Self> {
        let mut files = HashMap::new();
        for item in fs::read_dir(root).with_context(|| format!("Reading {}", root.display()))? {
            let item = item?;
            if !item.file_name().to_string_lossy().starts_with("status-")
                || !item.file_type()?.is_dir()
            {
                continue;
            }
            let path = item.path().join("events.jsonl");
            if path.is_file() {
                files.insert(format!("{:x}", Sha256::digest(fs::read(&path)?)), path);
            }
        }
        Ok(Self { files })
    }

    pub fn verify(
        &self,
        sha256: &str,
        expected: &[Reply],
        mode_request: Option<(&Value, u64)>,
    ) -> Result<()> {
        let path = self
            .files
            .get(sha256)
            .with_context(|| format!("Missing status trace {sha256}"))?;
        let raw = fs::read_to_string(path)?;
        ensure!(
            format!("{:x}", Sha256::digest(raw.as_bytes())) == sha256,
            "Trace changed during replay"
        );
        let events = raw
            .lines()
            .map(serde_json::from_str)
            .collect::<serde_json::Result<Vec<Value>>>()?;
        let end = events.last().context("Empty trace")?;
        ensure!(end["event"] == "stopped", "Incomplete trace");
        compare(expected, &Reply::recorded(&events)?)?;
        if let Some((request, reconnect_us)) = mode_request {
            let last = events
                .iter()
                .rev()
                .find(|e| e["event"] == "GETSTATUS")
                .context("Missing manifestation")?;
            let origin = last["time_us"]
                .as_u64()
                .context("Missing manifestation time")?;
            super::validation_evidence::verify_control_window(
                &end["activity"],
                request,
                origin,
                reconnect_us,
            )?;
        }
        Ok(())
    }
}

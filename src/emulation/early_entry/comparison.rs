//! Positive controls for the missing system page. Run only to the first blocked store.
use super::*;
use crate::firmware::memory_layout::VECTOR_TABLE_REGISTER;
use unicorn_engine::{RegisterARM, uc_error};

const PADS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/entry-probe.bin"));
const LCD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gpio-display-probe.bin"));
const USB: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/usb-entry-probe.bin"));

const PAD_TRIAL: &str = include_str!("../../../tests/fixtures/entry-signal-trial.json");
const LCD_TRIAL: &str = include_str!("../../../tests/fixtures/gpio-display-trial.json");
const USB_TRIAL: &str = include_str!("../../../tests/fixtures/usb-entry-trial.json");

pub(super) fn previous_probes(reference: &[u8]) -> Result<Vec<Value>> {
    [
        (
            "0.0.3",
            PADS,
            PAD_TRIAL,
            VECTOR_TABLE_REGISTER,
            APPLICATION_START as u32,
        ),
        (
            "0.0.4",
            LCD,
            LCD_TRIAL,
            VECTOR_TABLE_REGISTER,
            APPLICATION_START as u32,
        ),
        ("0.0.5", USB, USB_TRIAL, 0xe000_e010, 0),
    ]
    .into_iter()
    .map(|(version, payload, trial, address, value)| {
        let evidence: Value = serde_json::from_str(trial)?;
        let archived = evidence.get("package").unwrap_or(&evidence)["payload_sha256"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Missing {version} trial digest"))?;
        let payload_digest = digest(payload);
        let reset = checked_reset(payload, reference)?;
        let mut cpu = machine::prepare(payload, Default::default())?;
        let result = cpu.emu_start(reset, 0, 500_000, 2048);
        let trace = cpu.get_data();
        ensure!(
            result == Err(uc_error::WRITE_UNMAPPED)
                && trace.blocked_write == Some((address, 4, value)),
            "{version} did not stop at its expected first system write: {result:?}, {:?}",
            trace.blocked_write
        );
        Ok(json!({
            "version": version,
            "payload_sha256": payload_digest,
            "matches_trial_payload": payload_digest == archived,
            "reset_pc": hex(reset & !1),
            "blocked_pc": hex(cpu.reg_read(RegisterARM::PC)?),
            "blocked_write": hex(address),
            "instructions_before_write": trace.instructions.len() - 1,
        }))
    })
    .collect()
}

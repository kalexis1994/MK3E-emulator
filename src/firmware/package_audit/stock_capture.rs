//! Compare build 746 in RAM with two independent official installations.
//! UCX supplied transfer lengths. USBPcap supplied device status replies.
use super::{ApplicationImage, HEADER_SIZE};
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

const CAPTURE: &str = include_str!("../../../tests/fixtures/stock-ucx-1.2.1.json");
const STATUS: &str = include_str!("../../../tests/fixtures/stock-status-1.2.1.json");

fn compare_status(status: &Value, blocks: usize) -> Result<Value> {
    let pairs = status["leading_busy_idle_pairs"].as_u64();
    ensure!(
        pairs == Some(blocks as u64)
            && status["getstate"] == json!([2])
            && status["getstatus_count"] == 2 * blocks + 1
            && status["total_replies"] == 2 * blocks + 2
            && status["status_codes"] == json!({"0": 2 * blocks + 1})
            && status["last_getstatus"]["state"] == 7,
        "Official status sequence disagrees with the separate length capture"
    );
    Ok(json!({
        "source": "USBPcap, separate official 1.2.1 reinstall",
        "trace_sha256": status["trace_sha256"],
        "total_replies": status["total_replies"],
        "busy_idle_pairs": pairs,
        "matches_ucx_nonempty_out_count": true,
        "longest_getstatus": status["longest_getstatus"],
        "median_duration_us": status["median_duration_us"],
        "last_getstatus": status["last_getstatus"],
        "application_boot_proven_by_status": false
    }))
}

#[derive(Deserialize)]
struct Run {
    bytes: usize,
    count: usize,
}

#[derive(Deserialize)]
struct Boundary {
    vector_prefix_bytes: usize,
}

#[derive(Deserialize)]
struct Capture {
    trace_sha256: String,
    reference_zip_sha256: String,
    reference_application_bytes: usize,
    reference_member_bytes: usize,
    successful_nonempty_out_bytes: usize,
    out_runs: Vec<Run>,
    ghidra: Boundary,
    completion_timing: Value,
    payload_captured: bool,
}

impl Capture {
    fn compare(&self, payload: &[u8], block: usize) -> Result<Value> {
        ensure!(
            block > 0 && !self.payload_captured,
            "Unexpected UCX profile"
        );
        let prefix = self.ghidra.vector_prefix_bytes;
        ensure!(
            prefix == HEADER_SIZE
                && self.reference_application_bytes == payload.len()
                && self.reference_member_bytes == prefix + payload.len()
                && self.successful_nonempty_out_bytes == self.reference_member_bytes,
            "Stock capture and vector boundary disagree"
        );
        ensure!(
            self.out_runs
                .iter()
                .all(|run| run.count > 0 && (1..=block).contains(&run.bytes)),
            "Invalid observed transfer run"
        );
        let mut observed = self
            .out_runs
            .iter()
            .flat_map(|run| std::iter::repeat_n(run.bytes, run.count));
        let model = payload.chunks(block).map(<[u8]>::len);
        let observed_blocks = observed.clone().count();
        let status = compare_status(&serde_json::from_str(STATUS)?, observed_blocks)?;
        // Removing any one entry in the leading run of equal lengths gives
        // the same sequence. Lengths alone cannot locate metadata on USB.
        let interchangeable = observed
            .clone()
            .take_while(|&length| length == prefix)
            .count();
        let payload_only_matches = model.clone().eq(observed.clone());
        ensure!(
            observed.next() == Some(prefix),
            "Unexpected first OUT length"
        );
        ensure!(
            model.clone().eq(observed),
            "Ordered stock block lengths differ"
        );
        Ok(json!({
            "source": "Windows UCX, one official 1.2.1 reinstall, successful nonempty OUT completions",
            "trace_sha256": self.trace_sha256,
            "reference_zip_sha256": self.reference_zip_sha256,
            "observed_bytes": self.successful_nonempty_out_bytes,
            "observed_blocks": observed_blocks,
            "indistinguishable_prefix_positions_by_length": interchangeable,
            "prefix_bytes_from_vectors": prefix,
            "ram_payload_blocks": model.len(),
            "ram_payload_bytes": payload.len(),
            "payload_alone_matches_all_lengths": payload_only_matches,
            "remaining_lengths_match_ram_in_order": true,
            "completion_timing": self.completion_timing,
            "independent_status_comparison": status,
            "timing_simulated": false,
            "wire_content_verified": false,
            "loader_acceptance_of_custom_image": "unknown"
        }))
    }
}

pub(crate) fn compare(stock: &ApplicationImage, block: usize) -> Result<Value> {
    let capture: Capture = serde_json::from_str(CAPTURE)?;
    capture.compare(stock.bytes(), block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_order_and_error_codes_matter() -> Result<()> {
        let mut status: Value = serde_json::from_str(STATUS)?;
        compare_status(&status, 3023)?;
        assert!(compare_status(&status, 3022).is_err());
        status["leading_busy_idle_pairs"] = json!(0);
        assert!(compare_status(&status, 3023).is_err());
        status["leading_busy_idle_pairs"] = json!(3023);
        status["status_codes"] = json!({"0": 6046, "1": 1});
        assert!(compare_status(&status, 3023).is_err());
        Ok(())
    }

    #[test]
    fn equal_byte_totals_do_not_imply_equal_block_order() -> Result<()> {
        let mut capture: Capture = serde_json::from_str(CAPTURE)?;
        let payload = vec![0u8; capture.reference_application_bytes];
        capture.compare(&payload, 64)?;
        // Same total, same first length, short transfer in the middle.
        capture.out_runs[0].count -= 1;
        capture.out_runs.push(Run {
            bytes: 64,
            count: 1,
        });
        assert!(capture.compare(&payload, 64).is_err());
        Ok(())
    }

    #[test]
    fn boundary_and_transfer_size_are_separate_checks() -> Result<()> {
        let mut capture: Capture = serde_json::from_str(CAPTURE)?;
        let payload = vec![0u8; capture.reference_application_bytes];
        assert!(capture.compare(&payload, 0).is_err());
        assert!(capture.compare(&payload, 32).is_err());
        capture.ghidra.vector_prefix_bytes += 1;
        assert!(capture.compare(&payload, 64).is_err());
        Ok(())
    }
}

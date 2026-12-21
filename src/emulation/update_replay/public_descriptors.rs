use super::arturia_update::KeyLabUpdate;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

pub(super) fn verify(profile: &Value, reads: &Value, labels: &Value) -> Result<usize> {
    let mut keyboard = KeyLabUpdate::start()?;
    for (value, key) in [(0x0100, "device"), (0x0200, "configuration")] {
        ensure!(
            profile[key] == json!(keyboard.descriptor(value, 256)?),
            "Unexpected {key} descriptor"
        );
    }
    let strings = &labels["update"];
    for (index, expected) in [
        (1, &strings["manufacturer"]),
        (2, &strings["product"]),
        (4, &strings["additional_labels"][0]["text"]),
        (5, &strings["additional_labels"][1]["text"]),
        (6, &strings["interface_label"]),
    ] {
        let bytes = keyboard
            .descriptor(0x0300 + index, 256)?
            .context("Unexpected string stall")?;
        let words = bytes[2..]
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        ensure!(
            bytes[0] as usize == bytes.len()
                && bytes[1] == 3
                && String::from_utf16(&words)? == *expected,
            "String descriptor {index} differs"
        );
    }
    let mut count = 0;
    for capture in [reads, labels] {
        for event in capture["events"]
            .as_array()
            .context("Missing descriptor events")?
        {
            if event["event"] == "descriptor" {
                let value = u16::try_from(
                    event["value"]
                        .as_u64()
                        .context("Missing descriptor value")?,
                )?;
                let requested = usize::try_from(
                    event["requested"]
                        .as_u64()
                        .context("Missing request size")?,
                )?;
                ensure!(
                    event["returned"]
                        == keyboard
                            .descriptor(value, requested)?
                            .context("Unexpected descriptor stall")?
                            .len(),
                    "Descriptor {value:#x} response length differs"
                );
                count += 1;
            }
        }
    }
    ensure!(count == 16, "Incomplete public descriptor captures");
    Ok(count)
}

pub(super) fn verify_enumeration(evidence: &Value) -> Result<Value> {
    let profiles = &evidence["control"]["profiles"];
    let mut keyboard = KeyLabUpdate::start()?;
    let mut sequence = Vec::new();
    for (name, descriptor, requested) in [
        ("device", 0x0100, 18),
        ("qualifier", 0x0600, 10),
        ("languages", 0x0300, 256),
    ] {
        let response = keyboard.descriptor(descriptor, requested)?;
        let transaction = json!({
            "request": name, "requested": requested,
            "returned": response.as_ref().map_or(0,Vec::len),
            "usb_status": if response.is_none() {"0xc0000004"} else {"0x00000000"}
        });
        for profile in ["update", "normal"] {
            ensure!(
                profiles[profile][sequence.len()] == transaction,
                "Manual {profile} enumeration differs at {name}"
            );
        }
        sequence.push(transaction);
    }
    Ok(
        json!({"common_control_prefix":sequence, "modeled_next_dfu_state":keyboard.get_state()?,
        "historical_failed_request_identity":null}),
    )
}

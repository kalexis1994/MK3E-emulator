//! Link observed USB strings to the descriptor fields that actually reference them.
use super::Snapshot;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

const RECORD: &str = include_str!("../../../../tests/fixtures/usb-string-labels.json");

#[derive(Deserialize)]
struct Label {
    index: u8,
    text: String,
}

#[derive(Deserialize)]
struct Labels {
    manufacturer: String,
    product: String,
    interface_label: String,
    additional_labels: [Label; 2],
    #[serde(default)]
    midi_labels: Vec<Label>,
}

#[derive(Deserialize)]
struct Record {
    language: u16,
    normal: Labels,
    update: Labels,
}

pub(super) fn attach(snapshot: &Snapshot, report: &mut Value) -> Result<()> {
    let record: Record = serde_json::from_str(RECORD)?;
    let normal = report["mode"] == "normal";
    let labels = if normal { record.normal } else { record.update };
    let config = &snapshot.configuration;
    ensure!(
        record.language == 0x409
            && snapshot.device[14..17] == [1, 2, 3]
            && config.get(17) == Some(&6)
            && config[6] == if normal { 0 } else { 2 }
            && labels.additional_labels.each_ref().map(|s| s.index) == [4, 5],
        "Unexpected public string layout"
    );
    ensure!(
        normal
            || (snapshot.interface_label.as_ref() == Some(&labels.interface_label)
                && labels.midi_labels.is_empty()),
        "Inconsistent Update labels"
    );
    let [configuration, interface] = &labels.additional_labels;
    report["interface_label"] = json!(labels.interface_label);
    report["public_strings"] = json!({
        "language": "0x0409", "manufacturer": labels.manufacturer, "product": labels.product,
        "configuration_index": config[6], "dfu_interface_index": config[17],
        "dfu_interface": labels.interface_label,
        "unreferenced": {"4": configuration.text, "5": interface.text}
    });
    if normal {
        report["midi_cables"] = midi_cables(config, &labels.midi_labels)?;
    }
    Ok(())
}

fn midi_cables(mut descriptors: &[u8], strings: &[Label]) -> Result<Value> {
    let mut jacks = BTreeMap::new();
    let mut endpoints = BTreeMap::new();
    let mut streaming = false;
    let mut endpoint = None;
    while let Some(&length) = descriptors.first() {
        ensure!(
            (2..=descriptors.len()).contains(&usize::from(length)),
            "Malformed USB descriptor"
        );
        let (item, rest) = descriptors.split_at(length.into());
        descriptors = rest;
        match item {
            [9, 4, _, _, _, class, subclass, ..] => {
                streaming = (*class, *subclass) == (1, 3);
                endpoint = None;
            }
            [6, 0x24, 2, 1, id, index] | [9, 0x24, 3, 1, id, 1, _, _, index] if streaming => {
                ensure!(
                    jacks.insert(*id, (item[2], *index)).is_none(),
                    "Duplicate embedded jack"
                );
            }
            [_, 5, address, ..] if streaming => endpoint = Some(*address),
            [_, 0x25, 1, 4, ids @ ..] if streaming => {
                let address = endpoint.take().context("Missing MIDI endpoint")?;
                ensure!(
                    ids.len() == 4 && endpoints.insert(address, ids).is_none(),
                    "Bad MIDI cable list"
                );
            }
            _ => {}
        }
    }
    ensure!(
        strings.len() == 8 && jacks.len() == 8 && endpoints.len() == 2,
        "Incomplete MIDI labels"
    );
    let mut remaining = (7..=14).collect::<std::collections::BTreeSet<u8>>();
    let mut cables = Vec::new();
    for cable in 0..4 {
        let mut link = |address: u8, kind: u8| -> Result<&Label> {
            let id = endpoints.get(&address).context("Missing endpoint")?[cable];
            let (actual, index) = jacks.remove(&id).context("Unknown or repeated MIDI jack")?;
            ensure!(
                kind == actual && remaining.remove(&index),
                "Unexpected MIDI jack"
            );
            let label = &strings[usize::from(index - 7)];
            ensure!(label.index == index, "Incorrect string index");
            Ok(label)
        };
        let to_device = link(0x02, 2)?;
        let to_host = link(0x81, 3)?;
        ensure!(
            to_device.text == to_host.text,
            "Mismatched MIDI cable names"
        );
        cables.push(json!({"cable":cable, "name":to_host.text,
            "host_to_device_string":to_device.index, "device_to_host_string":to_host.index}));
    }
    Ok(Value::Array(cables))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firmware::package_audit::usb_modes::{NORMAL, observations};

    #[test]
    fn labels_distinguish_runtime_and_loader() -> Result<()> {
        let report = observations()?.report;
        assert_eq!(report["normal"]["interface_label"], "Firmware Updater");
        assert_eq!(
            report["update"]["public_strings"]["unreferenced"]["4"],
            "DFU Config"
        );
        assert_eq!(
            report["normal"]["public_strings"]["unreferenced"]["5"],
            "AUDIO Interface"
        );
        assert!(report["update"].get("midi_cables").is_none());
        let physical: Value = serde_json::from_str(NORMAL)?;
        for i in 0..4 {
            let cable = &report["normal"]["midi_cables"][i];
            assert_eq!(cable["name"], physical["ports"][i * 2]);
            assert_eq!(cable["host_to_device_string"], 7 + i * 2);
            assert_eq!(cable["device_to_host_string"], 8 + i * 2);
        }
        Ok(())
    }

    #[test]
    fn reject_reused_jack_or_incorrect_direction() -> Result<()> {
        let mut snapshot: Snapshot = serde_json::from_str(NORMAL)?;
        let labels = serde_json::from_str::<Record>(RECORD)?.normal.midi_labels;
        let last = snapshot.configuration.last_mut().unwrap();
        *last = 11;
        assert!(midi_cables(&snapshot.configuration, &labels).is_err());
        *snapshot.configuration.last_mut().unwrap() = 13;
        assert!(midi_cables(&snapshot.configuration, &labels).is_err());
        Ok(())
    }
}

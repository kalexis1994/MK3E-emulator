//! Decode sanitized, offline snapshots of the same physical 61-key unit.
mod public_strings;
use super::USB_PRODUCT_ID;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};

const NORMAL: &str = include_str!("../../../tests/fixtures/physical-usb.json");
const UPDATE: &str = include_str!("../../../tests/fixtures/physical-update-usb.json");

#[derive(Deserialize)]
struct Snapshot {
    device: [u8; 18],
    configuration: Vec<u8>,
    interface_label: Option<String>,
}

pub(crate) struct Observations {
    pub report: Value,
    pub transfer_size: usize,
}

fn le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn decode(snapshot: &Snapshot) -> Result<(Value, usize)> {
    let d = &snapshot.device;
    let c = &snapshot.configuration;
    ensure!(
        d[..2] == [18, 1] && d[17] == 1 && le(d, 8) == 0x1c75 && le(d, 10) == USB_PRODUCT_ID,
        "Unexpected KeyLab USB device"
    );
    ensure!(
        c.len() >= 9 && c[..2] == [9, 2] && usize::from(le(c, 2)) == c.len(),
        "Inconsistent USB configuration"
    );
    let mut interfaces = Vec::new();
    let mut endpoints = Vec::new();
    let mut functional = None;
    let mut rest = &c[9..];
    while !rest.is_empty() {
        let len = usize::from(rest[0]);
        ensure!((2..=rest.len()).contains(&len), "Invalid descriptor length");
        let (item, next) = rest.split_at(len);
        rest = next;
        match item[1] {
            4 => {
                ensure!(
                    len == 9 && item[2] as usize == interfaces.len() && item[3] == 0,
                    "Unexpected interface ordering"
                );
                interfaces.push([item[5], item[6], item[7]]);
            }
            5 => {
                ensure!(len >= 7 && !interfaces.is_empty(), "Malformed endpoint");
                endpoints.push(item[2]);
            }
            0x21 if interfaces.last() == Some(&[0xfe, 1, 2]) => {
                ensure!(
                    len == 9 && functional.replace(item).is_none(),
                    "Bad DFU functional descriptor"
                );
            }
            _ => {}
        }
    }
    let f = functional.context("Missing DFU functional descriptor")?;
    // DFU 1.1 table 4.2. These are advertised transport capabilities only.
    let flags = f[2];
    let transfer = le(f, 5);
    ensure!(
        transfer != 0 && interfaces.len() == usize::from(c[4]),
        "Invalid configuration fields"
    );
    // Both captures have the same product ID and DFU protocol. Match the
    // complete observed interface topology and revision before labeling either.
    let mode = match (le(d, 12), interfaces.as_slice(), endpoints.as_slice()) {
        (0x1201, [[254, 1, 2], [1, 1, 0], [1, 3, 0]], [2, 129]) => "normal",
        (0x0200, [[254, 1, 2]], []) if c.len() == 27 && c[13] == 0 => "update",
        _ => anyhow::bail!("Unrecognized KeyLab USB profile"),
    };
    Ok((
        json!({
            "mode":mode, "bcd_device":format!("0x{:04X}",le(d,12)),
            "configuration_bytes":c.len(),"interfaces":interfaces,"non_control_endpoints":endpoints,
            "ep0_max_packet":d[7],"interface_label":snapshot.interface_label,
            "dfu":{"attributes":flags,
            "advertised":{"download":flags & 1 != 0, "upload":flags & 2 != 0,
                "manifestation_tolerant":flags & 4 != 0,"will_detach":flags & 8 != 0},
            "detach_timeout_ms":le(f,3),"transfer_bytes":transfer,
            "bcd_dfu":format!("0x{:04X}",le(f,7))}
        }),
        transfer.into(),
    ))
}

pub(crate) fn observations() -> Result<Observations> {
    let normal: Snapshot = serde_json::from_str(NORMAL)?;
    let update: Snapshot = serde_json::from_str(UPDATE)?;
    let (mut app, _) = decode(&normal)?;
    let (mut loader, transfer_size) = decode(&update)?;
    ensure!(
        app["mode"] == "normal" && loader["mode"] == "update",
        "USB fixtures swapped"
    );
    public_strings::attach(&normal, &mut app)?;
    public_strings::attach(&update, &mut loader)?;
    Ok(Observations {
        transfer_size,
        report: json!({
            "source":"offline Windows hub, driver and USBPcap observations on one KeyLab Essential 61 mk3",
            "vid_pid":"1C75:028C","normal":app,"update":loader,
            "loader_acceptance_verified":false,"erase_geometry_verified":false
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_modes_advertise_dfu_but_only_one_has_midi() -> Result<()> {
        let observed = observations()?;
        assert_eq!(observed.transfer_size, 64);
        let modes = observed.report;
        assert_eq!(modes["normal"]["dfu"]["bcd_dfu"], "0x0110");
        assert_eq!(modes["update"]["dfu"]["bcd_dfu"], "0x011A");
        assert_eq!(modes["update"]["interface_label"], "MCU Flash");
        assert_eq!(
            modes["update"]["dfu"]["advertised"],
            json!({
                "download":true, "upload":true, "manifestation_tolerant":false, "will_detach":true
            })
        );
        assert_eq!(modes["loader_acceptance_verified"], false);
        assert_eq!(modes["erase_geometry_verified"], false);
        assert_eq!(modes["update"]["non_control_endpoints"], json!([]));
        assert_eq!(modes["normal"]["non_control_endpoints"], json!([2, 129]));
        Ok(())
    }

    #[test]
    fn ambiguous_or_truncated_captures_do_not_identify_update_mode() -> Result<()> {
        let mut sample: Snapshot = serde_json::from_str(UPDATE)?;
        sample.device[12..14].copy_from_slice(&0x1201u16.to_le_bytes());
        assert!(decode(&sample).is_err());
        for (offset, value) in [(4, 3), (9, 0), (13, 1), (18, 20), (19, 0), (23, 0)] {
            let mut sample: Snapshot = serde_json::from_str(UPDATE)?;
            sample.configuration[offset] = value;
            assert!(decode(&sample).is_err());
        }
        let mut sample: Snapshot = serde_json::from_str(UPDATE)?;
        while sample.configuration.pop().is_some() {
            assert!(decode(&sample).is_err());
        }
        Ok(())
    }
}

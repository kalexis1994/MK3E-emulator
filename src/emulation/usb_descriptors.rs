//! Read the firmware's control transfer buffers before the USB controller
//! splits them into packets. Resolve cable order from the endpoint jack IDs.
use super::{
    cortex_m::{Processor, read_word},
    virtual_usb::{complete, setup},
};
use crate::firmware::memory_layout::{SRAM, USB_CONTROLLER};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize)]
pub struct MidiPort {
    pub cable: u8,
    pub host_to_device: String,
    pub device_to_host: String,
}

pub(super) fn device(cpu: &mut Processor) -> Result<[u8; 18]> {
    let bytes = descriptor(cpu, 1, 0, 18)?;
    ensure!(
        bytes[8..12] == [0x75, 0x1c, 0x8c, 2],
        "Unexpected USB product"
    );
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("Expected an 18-byte USB device descriptor"))
}

pub(super) fn configuration(cpu: &mut Processor) -> Result<Vec<u8>> {
    let header = descriptor(cpu, 2, 0, 9)?;
    let length = u16::from_le_bytes([header[2], header[3]]);
    ensure!(
        (9..=1024).contains(&length),
        "Unexpected configuration length"
    );
    descriptor(cpu, 2, 0, length)
}

pub(super) fn midi_ports(cpu: &mut Processor, configuration: &[u8]) -> Result<Vec<MidiPort>> {
    let (outgoing, incoming) = jack_names(configuration)?;
    let mut ports = Vec::new();
    for (cable, (out_id, in_id)) in outgoing.into_iter().zip(incoming).enumerate() {
        ports.push(MidiPort {
            cable: cable as u8,
            host_to_device: string(cpu, out_id)?,
            device_to_host: string(cpu, in_id)?,
        });
    }
    Ok(ports)
}

fn jack_names(mut data: &[u8]) -> Result<(Vec<u8>, Vec<u8>)> {
    let mut endpoint = 0;
    let mut names = BTreeMap::new();
    let mut endpoints = BTreeMap::new();
    while let Some(&length) = data.first() {
        ensure!(
            length >= 2 && length as usize <= data.len(),
            "Invalid descriptor length"
        );
        let (record, rest) = data.split_at(length as usize);
        match record {
            [_, 0x24, 2 | 3, 1, jack, .., name] => {
                names.insert(*jack, *name);
            }
            [_, 5, address, ..] => endpoint = *address,
            [_, 0x25, 1, count, jacks @ ..] if *count as usize == jacks.len() => {
                endpoints.insert(endpoint, jacks);
            }
            _ => {}
        }
        data = rest;
    }
    let resolve = |address: u8| -> Result<Vec<u8>> {
        let ids = endpoints.get(&address).copied().unwrap_or_default();
        ensure!(ids.len() == 4, "Expected four MIDI cables");
        ids.iter()
            .map(|id| {
                names
                    .get(id)
                    .copied()
                    .ok_or_else(|| anyhow::anyhow!("Unknown MIDI jack {id}"))
            })
            .collect()
    };
    Ok((resolve(2)?, resolve(0x81)?))
}

fn string(cpu: &mut Processor, index: u8) -> Result<String> {
    let bytes = descriptor(cpu, 3, index, 255)?;
    ensure!(bytes.len().is_multiple_of(2), "Partial UTF-16 string");
    let units: Vec<_> = bytes[2..]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    Ok(String::from_utf16(&units)?)
}

fn descriptor(cpu: &mut Processor, kind: u8, index: u8, length: u16) -> Result<Vec<u8>> {
    let [low, high] = length.to_le_bytes();
    let language = if kind == 3 { [9, 4] } else { [0, 0] };
    setup(
        cpu,
        [0x80, 6, index, kind, language[0], language[1], low, high],
    )?;
    let count = read_word(cpu, USB_CONTROLLER + 0x50)?;
    let address = u64::from(read_word(cpu, USB_CONTROLLER + 0x4c)?);
    ensure!(
        (2..=u32::from(length)).contains(&count)
            && (kind == 3 || count == u32::from(length))
            && SRAM.contains(&address)
            && address + u64::from(count) <= SRAM.end,
        "Invalid USB descriptor buffer"
    );
    let bytes = cpu.mem_read_as_vec(address, count as usize)?;
    ensure!(
        bytes[1] == kind && (kind != 3 || u32::from(bytes[0]) == count),
        "Unexpected descriptor"
    );
    complete(cpu, 0)?;
    Ok(bytes)
}

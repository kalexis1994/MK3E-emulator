//! Host-side simulation at the USB controller callback boundary.
//! The firmware owns descriptors, endpoint buffers, framing and parsing.
use super::{
    HostMessage, MidiCable, MidiPort,
    cortex_m::{Processor, invoke, read_word},
    usb_descriptors,
};
use crate::firmware::{memory_layout::*, routines::*};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::VecDeque;

const SETUP_BUFFER: u64 = USB_CONTROLLER + 0x2c0;
const IN_1: u64 = USB_CONTROLLER + 0x60;
const OUT_2: u64 = USB_CONTROLLER + 0x1c8;
const BUFFER: u64 = 20;
const LENGTH: u64 = 24;
const RECEIVED: u64 = 28;

#[derive(Debug, Serialize)]
pub struct UsbTransfer {
    pub scan: u32,
    pub endpoint: u8,
    pub bytes: Vec<u8>,
}

#[derive(Default)]
pub(super) struct VirtualUsb {
    pub descriptor: Option<[u8; 18]>,
    pub configuration: Vec<u8>,
    pub ports: Vec<MidiPort>,
    pub transfers: VecDeque<UsbTransfer>,
}

impl VirtualUsb {
    pub fn enumerate(&mut self, cpu: &mut Processor) -> Result<()> {
        ensure!(self.descriptor.is_none(), "Virtual USB already connected");
        let context = cpu.context_init()?;
        let result = self.reset_and_configure(cpu);
        cpu.context_restore(&context)?;
        result
    }

    fn reset_and_configure(&mut self, cpu: &mut Processor) -> Result<()> {
        invoke(cpu, USB_RESET, &[USB_CONTROLLER as u32])?;
        let descriptor = usb_descriptors::device(cpu)?;
        setup(cpu, [0, 5, 1, 0, 0, 0, 0, 0])?;
        complete(cpu, 0)?;
        let configuration = usb_descriptors::configuration(cpu)?;
        let ports = usb_descriptors::midi_ports(cpu, &configuration)?;
        setup(cpu, [0, 9, 1, 0, 0, 0, 0, 0])?;
        complete(cpu, 0)?;
        ensure!(
            read_word(cpu, OUT_2 + 16)? == 64 && read_word(cpu, IN_1 + 16)? == 64,
            "Missing MIDI endpoints"
        );
        self.descriptor = Some(descriptor);
        self.configuration = configuration;
        self.ports = ports;
        Ok(())
    }

    pub fn send(
        &mut self,
        cpu: &mut Processor,
        cable: MidiCable,
        message: &HostMessage,
    ) -> Result<()> {
        ensure!(
            self.descriptor.is_some(),
            "Enumerate the virtual device first"
        );
        let context = cpu.context_init()?;
        let result = message.packets(cable)?.chunks(64).try_for_each(|packet| {
            let buffer = u64::from(read_word(cpu, OUT_2 + BUFFER)?);
            ensure!(
                SRAM.contains(&buffer) && buffer + 64 <= SRAM.end,
                "Invalid receive buffer"
            );
            cpu.mem_write(buffer, packet)?;
            let next = buffer as u32 + packet.len() as u32;
            cpu.mem_write(OUT_2 + BUFFER, &next.to_le_bytes())?;
            cpu.mem_write(OUT_2 + RECEIVED, &(packet.len() as u32).to_le_bytes())?;
            invoke(cpu, USB_OUT_RECEIVED, &[USB_CONTROLLER as u32, 2])?;
            self.record(cpu, 2, packet.to_vec());
            Ok(())
        });
        cpu.context_restore(&context)?;
        result
    }

    pub fn poll(&mut self, cpu: &mut Processor) -> Result<()> {
        let context = cpu.context_init()?;
        let result = self.read_in_endpoint(cpu);
        cpu.context_restore(&context)?;
        result
    }

    fn read_in_endpoint(&mut self, cpu: &mut Processor) -> Result<()> {
        let time = read_word(cpu, PERFORMANCE_TIMER)?.wrapping_add(100);
        cpu.mem_write(PERFORMANCE_TIMER, &time.to_le_bytes())?;
        invoke(cpu, POLL_USB_MIDI, &[])?;
        let count = read_word(cpu, IN_1 + LENGTH)? as usize;
        if count != 0 {
            let buffer = u64::from(read_word(cpu, IN_1 + BUFFER)?);
            ensure!(
                count <= 64
                    && count.is_multiple_of(4)
                    && SRAM.contains(&buffer)
                    && buffer + count as u64 <= SRAM.end,
                "Invalid MIDI IN transfer"
            );
            self.record(cpu, 0x81, cpu.mem_read_as_vec(buffer, count)?);
            complete(cpu, 1)?;
            cpu.mem_write(IN_1 + LENGTH, &0_u32.to_le_bytes())?;
        }
        Ok(())
    }

    fn record(&mut self, cpu: &Processor, endpoint: u8, bytes: Vec<u8>) {
        if self.transfers.len() == 1024 {
            self.transfers.pop_front();
        }
        self.transfers.push_back(UsbTransfer {
            scan: cpu.get_data().trace.synthetic_ticks,
            endpoint,
            bytes,
        });
    }
}

pub(super) fn setup(cpu: &mut Processor, request: [u8; 8]) -> Result<()> {
    cpu.mem_write(SETUP_BUFFER, &request)?;
    invoke(cpu, USB_SETUP, &[USB_CONTROLLER as u32])
}
pub(super) fn complete(cpu: &mut Processor, endpoint: u32) -> Result<()> {
    invoke(cpu, USB_IN_COMPLETE, &[USB_CONTROLLER as u32, endpoint])
}

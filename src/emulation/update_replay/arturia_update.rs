//! Device-specific behavior observed on the KeyLab. Keep the profile an external input.
use super::{
    boot_paths::{self, Candidate},
    stm32g0_usb::{Profile, UsbPeripheral},
    usb_dfu::{Dfu, State},
};
use anyhow::{Result, ensure};
use serde::Serialize;

pub(super) const BLOCK_BYTES: usize = 64;
#[rustfmt::skip]
const CONFIGURATION: [u8; 27] = [
    9, 2, 27, 0, 1, 1, 2, 0x80, 50, // configuration
    9, 4, 0, 0, 0, 0xfe, 1, 2, 6, // Update interface
    9, 0x21, 0x0b, 255, 0, BLOCK_BYTES as u8, 0, 0x1a, 1, // DFU functional descriptor
];

#[derive(Debug, Serialize)]
pub(super) struct Reconnection {
    pub mode_request_duration_us: u64,
    pub disconnect_us: u64,
    pub reconnect_us: u64,
    pub profile_us: u64,
    pub observed_profile: Profile,
    pub candidate_paths: Vec<Candidate>,
}

pub(super) struct KeyLabUpdate {
    usb: UsbPeripheral,
    dfu: Dfu,
    mode_requested: bool,
}

impl KeyLabUpdate {
    pub fn start() -> Result<Self> {
        let mut usb = UsbPeripheral::default();
        usb.connect()?;
        usb.enumerate(Profile::Update)?;
        Ok(Self {
            usb,
            dfu: Dfu::default(),
            mode_requested: false,
        })
    }

    /// None indicates a control pipe STALL, distinct from a successful empty reply.
    pub fn descriptor(&mut self, value: u16, requested: usize) -> Result<Option<Vec<u8>>> {
        self.usb.begin_update_setup()?;
        let mut bytes = match value {
            0x0100 => vec![
                18, 1, 0, 2, 0, 0, 0, 64, 0x75, 0x1c, 0x8c, 2, 0, 2, 1, 2, 3, 1,
            ],
            0x0200 => CONFIGURATION.to_vec(),
            0x0300 => vec![4, 3, 9, 4],
            0x0600 if requested == 10 => {
                self.usb.stall();
                return Ok(None);
            }
            _ => {
                let label = match value {
                    0x0301 => "Arturia",
                    0x0302 => "Keylab Essential 3 DFU",
                    0x0304 => "DFU Config",
                    0x0305 => "DFU Interface",
                    0x0306 => "MCU Flash",
                    _ => anyhow::bail!("Descriptor outside the public Update profile"),
                };
                let mut descriptor = vec![0, 3];
                descriptor.extend(label.encode_utf16().flat_map(u16::to_le_bytes));
                descriptor[0] = u8::try_from(descriptor.len())?;
                descriptor
            }
        };
        bytes.truncate(requested);
        Ok(Some(bytes))
    }

    pub fn get_state(&mut self) -> Result<String> {
        self.usb.begin_update_setup()?;
        self.usb.control_in(&[self.dfu.state() as u8])
    }

    pub fn get_status(&mut self) -> Result<String> {
        self.usb.begin_update_setup()?;
        self.usb.control_in(&self.dfu.status()?)
    }

    pub fn first_upload(&mut self) -> Result<bool> {
        self.usb.begin_update_setup()?;
        ensure!(
            self.dfu.state() == State::Idle,
            "Only idle upload was observed"
        );
        self.usb.stall();
        self.dfu.unexpected_request();
        Ok(self.usb.stalled())
    }

    pub fn block(&mut self) -> Result<()> {
        self.usb.begin_update_setup()?;
        self.dfu.queue_block()
    }

    pub fn finish(&mut self) -> Result<()> {
        self.usb.begin_update_setup()?;
        self.dfu.finish_download()
    }

    pub fn request_application_mode(&mut self, submitted_us: u64) -> Result<()> {
        ensure!(
            self.dfu.state() == State::Manifest && !self.mode_requested,
            "Expected a single application-mode request after manifestation"
        );
        self.usb.begin_update_setup()?;
        self.usb.advance(submitted_us)?;
        self.mode_requested = true;
        Ok(())
    }

    /// Branch at manifestation without replacing the recorded profile or inventing elapsed time.
    pub fn simulate_boot_path(&self, path: boot_paths::BootPath) -> Result<Option<Profile>> {
        ensure!(
            self.dfu.state() == State::Manifest,
            "Download has not reached manifestation"
        );
        let mut detached = self.usb.clone();
        detached.disconnect()?;
        path.simulate(detached, 0, 0)
    }

    // Completion is a host timestamp. The hub may report disconnect slightly earlier.
    pub fn replay_reconnection(
        mut self,
        until_disconnect_us: u64,
        detached_us: u64,
        enumeration_us: u64,
        mode_request_duration_us: u64,
        observed_profile: Profile,
    ) -> Result<Reconnection> {
        ensure!(self.mode_requested, "Missing application-mode request");
        ensure!(
            until_disconnect_us > 0 && detached_us > 0 && enumeration_us > 0,
            "Missing port interval"
        );
        let disconnect_us = self.usb.advance(until_disconnect_us)?;
        self.usb.disconnect()?;
        let candidate_paths =
            boot_paths::compare_paths(&self.usb, detached_us, enumeration_us, observed_profile)?;
        let reconnect_us = self.usb.advance(detached_us)?;
        let profile_us = self.usb.advance(enumeration_us)?;
        Ok(Reconnection {
            candidate_paths,
            mode_request_duration_us,
            disconnect_us,
            reconnect_us,
            profile_us,
            observed_profile,
        })
    }
}

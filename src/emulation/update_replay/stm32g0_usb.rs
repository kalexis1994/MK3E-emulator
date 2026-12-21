//! USB peripheral model at the full-speed control endpoint boundary.
use super::super::lcd_trace::DPLUS_PULLUP;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Profile {
    Update,
    Normal,
}

#[derive(Debug, Default, Clone)]
pub(super) struct UsbPeripheral {
    // Only model the BCDR pull-up bit. Host edges do not identify actual register writes.
    bcdr: u32,
    profile: Option<Profile>,
    stalled: bool,
    elapsed_us: u64,
}

impl UsbPeripheral {
    pub fn profile(&self) -> Option<Profile> {
        self.profile
    }

    pub fn connect(&mut self) -> Result<()> {
        ensure!(self.bcdr & DPLUS_PULLUP == 0, "USB already attached");
        self.bcdr |= DPLUS_PULLUP;
        Ok(())
    }

    pub fn enumerate(&mut self, profile: Profile) -> Result<()> {
        ensure!(
            self.bcdr & DPLUS_PULLUP != 0 && self.profile.is_none(),
            "Expected USB enumeration"
        );
        self.profile = Some(profile);
        Ok(())
    }

    pub fn disconnect(&mut self) -> Result<()> {
        ensure!(self.bcdr & DPLUS_PULLUP != 0, "USB already detached");
        self.bcdr &= !DPLUS_PULLUP;
        self.profile = None;
        self.stalled = false;
        Ok(())
    }

    pub fn begin_update_setup(&mut self) -> Result<()> {
        ensure!(
            self.profile == Some(Profile::Update),
            "DFU requires the Update profile"
        );
        // A new SETUP clears an EP0 protocol stall, independently of DFU status.
        self.stalled = false;
        Ok(())
    }

    pub fn stall(&mut self) {
        self.stalled = true;
    }

    pub fn stalled(&self) -> bool {
        self.stalled
    }

    pub fn control_in(&self, bytes: &[u8]) -> Result<String> {
        ensure!(self.profile.is_some() && !self.stalled, "EP0 unavailable");
        ensure!(bytes.len() <= 64, "Expected one full-speed packet");
        Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub fn advance(&mut self, us: u64) -> Result<u64> {
        self.elapsed_us = self
            .elapsed_us
            .checked_add(us)
            .ok_or_else(|| anyhow::anyhow!("USB replay time overflow"))?;
        Ok(self.elapsed_us)
    }
}

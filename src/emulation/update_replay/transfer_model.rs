use super::{
    arturia_update::{BLOCK_BYTES, KeyLabUpdate, Reconnection},
    recordings::Reply,
    stm32g0_usb::Profile,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;

pub(super) fn download(bytes: usize) -> Result<(KeyLabUpdate, Vec<Reply>)> {
    let mut keyboard = KeyLabUpdate::start()?;
    let mut replies = vec![Reply::State(keyboard.get_state()?)];
    for _ in 0..bytes.div_ceil(BLOCK_BYTES) {
        keyboard.block()?;
        replies.push(Reply::Status(keyboard.get_status()?));
        replies.push(Reply::Status(keyboard.get_status()?));
    }
    keyboard.finish()?;
    replies.push(Reply::Status(keyboard.get_status()?));
    Ok((keyboard, replies))
}

pub(super) fn idle_checks(count: usize) -> Result<Vec<Reply>> {
    let mut keyboard = KeyLabUpdate::start()?;
    let mut replies = Vec::new();
    for _ in 0..count {
        replies.push(Reply::State(keyboard.get_state()?));
        replies.push(Reply::Status(keyboard.get_status()?));
        replies.push(Reply::State(keyboard.get_state()?));
    }
    Ok(replies)
}

pub(super) fn first_upload() -> Result<Vec<Reply>> {
    let mut keyboard = KeyLabUpdate::start()?;
    let mut replies = vec![
        Reply::State(keyboard.get_state()?),
        Reply::Status(keyboard.get_status()?),
        Reply::State(keyboard.get_state()?),
    ];
    ensure!(keyboard.first_upload()?, "Expected EP0 stall");
    replies.push(Reply::UploadStall);
    replies.push(Reply::State(keyboard.get_state()?));
    replies.push(Reply::State(keyboard.get_state()?));
    replies.push(Reply::Status(keyboard.get_status()?));
    Ok(replies)
}

#[derive(Deserialize)]
pub(super) struct ModeRequest {
    request: String,
    family: String,
    direction: String,
    phase: String,
    submitted_us: u64,
    completed_us: u64,
}

#[derive(Deserialize)]
pub(super) struct PortTiming {
    stage: Profile,
    manifest_to_disconnect_us: u64,
    detached_us: u64,
    connect_to_profile_us: u64,
}

impl ModeRequest {
    pub fn replay(self, mut keyboard: KeyLabUpdate, timing: PortTiming) -> Result<Reconnection> {
        ensure!(
            self.request == "ARTURIA_APP_MODE_CANDIDATE"
                && self.family == "class"
                && self.direction == "out"
                && self.phase == "complete",
            "Missing completed Arturia application-mode request"
        );
        ensure!(
            self.submitted_us > 0 && self.completed_us > self.submitted_us,
            "Invalid control times"
        );
        keyboard.request_application_mode(self.submitted_us)?;
        let delay = timing
            .manifest_to_disconnect_us
            .checked_sub(self.submitted_us)
            .context("Disconnect precedes request")?;
        let result = keyboard.replay_reconnection(
            delay,
            timing.detached_us,
            timing.connect_to_profile_us,
            self.completed_us - self.submitted_us,
            timing.stage,
        )?;
        ensure!(
            self.completed_us < result.reconnect_us,
            "Control completion after reconnect"
        );
        Ok(result)
    }
}

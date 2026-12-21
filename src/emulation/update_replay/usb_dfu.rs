//! State changes visible in the recorded DFU subset. No payload or flash model.
use anyhow::{Result, bail, ensure};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub(super) enum State {
    #[default]
    Idle = 2,
    DownloadSync = 3,
    Busy = 4,
    DownloadIdle = 5,
    ManifestSync = 6,
    Manifest = 7,
    Error = 10,
}

#[derive(Default)]
pub(super) struct Dfu {
    state: State,
}

impl Dfu {
    pub fn state(&self) -> State {
        self.state
    }

    pub fn queue_block(&mut self) -> Result<()> {
        ensure!(
            matches!(self.state, State::Idle | State::DownloadIdle),
            "Cannot queue block in {:?}",
            self.state
        );
        self.state = State::DownloadSync;
        Ok(())
    }

    pub fn finish_download(&mut self) -> Result<()> {
        ensure!(self.state == State::DownloadIdle, "Incomplete download");
        self.state = State::ManifestSync;
        Ok(())
    }

    pub fn unexpected_request(&mut self) {
        self.state = State::Error;
    }

    pub fn status(&mut self) -> Result<[u8; 6]> {
        use State::*;
        self.state = match self.state {
            DownloadSync => Busy,
            Busy => DownloadIdle,
            ManifestSync => Manifest,
            Manifest => bail!("No captured status after manifestation"),
            unchanged => unchanged,
        };
        let error = if self.state == Error { 0x0f } else { 0 };
        let poll_ms = u8::from(self.state == Manifest);
        Ok([error, poll_ms, 0, 0, self.state as u8, 0])
    }
}

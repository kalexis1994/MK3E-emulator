use super::{Framebuffer, HEIGHT, WIDTH, framebuffer::BUFFER_SIZE};
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelTransfer {
    Command(Vec<u8>),
    Data(Vec<u8>),
}

pub const TRANSFERS_PER_FRAME: usize = (HEIGHT / 8) * 3;

pub fn decode_frame(transfers: &[PanelTransfer]) -> Result<Framebuffer> {
    ensure!(
        transfers.len() == TRANSFERS_PER_FRAME,
        "Expected three transfers per page"
    );
    let mut bytes = [0; BUFFER_SIZE];
    for (page, group) in transfers.chunks_exact(3).enumerate() {
        let [
            PanelTransfer::Command(row),
            PanelTransfer::Command(column),
            PanelTransfer::Data(data),
        ] = group
        else {
            anyhow::bail!("Invalid transfer order on page {page}");
        };
        ensure!(
            row == &[0xB0 + page as u8] && column == &[0x10, 0x04],
            "Unexpected page address {page}"
        );
        ensure!(data.len() == WIDTH, "Invalid byte count on page {page}");
        bytes[page * WIDTH..(page + 1) * WIDTH].copy_from_slice(data);
    }
    Ok(Framebuffer(bytes))
}

pub fn startup_frame(transfers: &[PanelTransfer]) -> Result<Framebuffer> {
    ensure!(transfers.len() == 58, "Unexpected startup transfer count");
    // Seven setup commands, one frame, three display commands and the logo.
    decode_frame(&transfers[7..31])?;
    decode_frame(&transfers[34..])
}

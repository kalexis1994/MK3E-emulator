//! The two halves carry the same register sample in opposite polarities.
#[path = "../../firmware/custom-firmware/src/font.rs"]
mod font;

pub fn render(mask: u32, control: u32) -> [u8; 128] {
    let mut text = *b"RF M0 MSP";
    if mask & 1 != 0 {
        text[4] = b'1';
    }
    if control & 2 != 0 {
        text[6] = b'P';
    }
    let mut page = [0u8; 128];
    page[..6].copy_from_slice(&[0xff, 0xff, 0, 0x7e, 0, 0x3c]);
    for (cell, letter) in page[9..63].chunks_exact_mut(6).zip(text) {
        cell[..5].copy_from_slice(&font::columns(letter));
    }
    // The last column must differ from both solid backgrounds.
    page[63] = 0x5a;
    for i in 0..64 {
        page[i + 64] = !page[i];
    }
    page
}

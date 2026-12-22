//! One LCD page, 128 columns by 8 pixels. The four digits are hexadecimal.
#[path = "../../firmware/custom-firmware/src/font.rs"]
mod font;

pub fn render(row: &mut [u8; 128], ticks: u16) {
    // Seven characters and four hex digits, with the right half in reverse video.
    for (index, cell) in row[4..124].chunks_exact_mut(6).enumerate() {
        let letter = match index {
            1..=7 => b"RF RUST"[index - 1],
            10..=13 => b"TICK"[index - 10],
            15..=18 => b"0123456789ABCDEF"[usize::from((ticks >> (4 * (18 - index))) & 15)],
            _ => b' ',
        };
        let background = if index < 9 { 0 } else { 255 };
        for (dst, bits) in cell.iter_mut().zip(font::columns(letter)) {
            *dst = background ^ bits;
        }
        cell[5] = background;
    }
    row[..4].fill(0);
    row[124..].fill(255);
}

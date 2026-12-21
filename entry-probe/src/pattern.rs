//! Logical IDs 28 through 35, in the stock pad routing order.
pub const STEPS: [(u8, [u8; 3]); 3] =
    [(0x81, [60, 0, 60]), (0x18, [0, 60, 60]), (0x66, [0, 60, 0])];

pub fn colors(step: usize) -> [[u8; 3]; 8] {
    let (mask, rgb) = STEPS[step];
    core::array::from_fn(|i| if mask & (1 << i) != 0 { rgb } else { [0; 3] })
}

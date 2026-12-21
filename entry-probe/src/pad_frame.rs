//! One complete lamp chain per burst, with an explicit low interval at the end.
const PAD_SLOTS: [usize; 8] = [25, 24, 23, 22, 32, 33, 34, 35];
const PREFIX: usize = 170;
const DATA_END: usize = PREFIX + 36 * 24;
pub const PULSE_COUNT: usize = DATA_END + 256;

pub fn encode(pulses: &mut [u16; PULSE_COUNT], pads: [[u8; 3]; 8]) {
    pulses[0] = 5;
    pulses[1..PREFIX].fill(0);
    pulses[PREFIX..DATA_END].fill(5);
    pulses[DATA_END..].fill(0);
    for (slot, [red, green, blue]) in PAD_SLOTS.into_iter().zip(pads) {
        let start = PREFIX + slot * 24;
        for (byte, component) in [green, red, blue].into_iter().enumerate() {
            for bit in 0..8 {
                if component & (0x80 >> bit) != 0 {
                    pulses[start + byte * 8 + bit] = 10;
                }
            }
        }
    }
}

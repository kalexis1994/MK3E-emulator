//! Shared 1209:0001 test ID, in-house only. Never distribute devices with it.
//! https://pid.codes/1209/0001/ — the host checks all descriptors and two live reads.
pub const DEVICE: [u8; 18] = [18, 1, 0, 2, 0, 0, 0, 64, 9, 0x12, 1, 0, 5, 0, 1, 2, 0, 1];
pub const CONFIG: [u8; 18] = [9, 2, 18, 0, 1, 1, 3, 0x80, 50, 9, 4, 0, 0, 0, 0xff, 0, 0, 0];

pub struct Entry {
    registers: [u8; 3],
    reads: u16,
}

impl Entry {
    pub fn new(registers: [u8; 3]) -> Self {
        Self {
            registers,
            reads: 0,
        }
    }

    pub fn string(&mut self, index: u8, language: u16, output: &mut [u8; 64]) -> Option<usize> {
        let mut marker = *b"RF05-00-00-00-0000";
        let text: &[u8] = match (index, language) {
            (0, 0) => {
                output[..4].copy_from_slice(&[4, 3, 9, 4]);
                return Some(4);
            }
            (1, 0x409) => b"RackForge",
            (2, 0x409) => b"RackForge Entry 0.0.5",
            (3, 0x409) => {
                self.reads = self.reads.wrapping_add(1);
                let [hi, lo] = self.reads.to_be_bytes();
                let [mask, control, exception] = self.registers;
                let hex = b"0123456789ABCDEF";
                for (start, value) in [5, 8, 11, 14, 16]
                    .into_iter()
                    .zip([mask, control, exception, hi, lo])
                {
                    marker[start] = hex[usize::from(value >> 4)];
                    marker[start + 1] = hex[usize::from(value & 15)];
                }
                &marker
            }
            _ => return None,
        };
        let size = 2 + 2 * text.len();
        output[0] = size as u8;
        output[1] = 3;
        for (bytes, value) in output[2..size].chunks_exact_mut(2).zip(text) {
            bytes.copy_from_slice(&[*value, 0]);
        }
        Some(size)
    }
}

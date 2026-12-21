//! Pre-render the split light/dark 128 x 64 marker at compile time.
const LETTERS: [[u8; 7]; 4] = [
    [30, 17, 17, 30, 20, 18, 17], // R
    [31, 16, 16, 30, 16, 16, 16], // F
    [14, 17, 17, 17, 17, 17, 14], // 0
    [2, 6, 10, 18, 31, 2, 2],     // 4
];

const fn render() -> [u8; 1024] {
    let mut pixels = [0; 1024];
    let mut y = 0;
    while y < 64 {
        let mut x = 0usize;
        while x < 128 {
            let local = x % 64;
            let cell = local.saturating_sub(5usize);
            let ink = local >= 5
                && cell < 55
                && cell % 30 < 25
                && y >= 14
                && y < 49
                && LETTERS[x / 64 * 2 + cell / 30][(y - 14) / 5] & (16 >> (cell % 30 / 5)) != 0;
            let panel = x < 64 || x == 125 || x == 126 || y == 1 || y == 2 || y == 61 || y == 62;
            if (panel ^ ink) && x >= 1 && x < 127 && y >= 1 && y < 63 {
                pixels[(y / 8) * 128 + x] |= 1 << (y % 8);
            }
            x += 1;
        }
        y += 1;
    }
    pixels
}

pub static RF_04: [u8; 1024] = render();

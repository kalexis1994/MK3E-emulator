use anyhow::Result;
use std::{fs::File, path::Path};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
pub const BUFFER_SIZE: usize = WIDTH * HEIGHT / 8;

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Framebuffer(pub(super) [u8; BUFFER_SIZE]);

impl Framebuffer {
    pub(crate) fn from_pages(bytes: [u8; BUFFER_SIZE]) -> Self {
        Self(bytes)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn locate_pixel(x: usize, y: usize) -> Option<(usize, usize)> {
        (x < WIDTH && y < HEIGHT).then(|| ((y / 8) * WIDTH + x, y % 8))
    }

    pub fn rgb_pixels(&self, scale: usize) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(WIDTH * HEIGHT * scale * scale * 3);
        for y in 0..HEIGHT * scale {
            for x in 0..WIDTH * scale {
                let (offset, bit) =
                    Self::locate_pixel(x / scale, y / scale).expect("within display");
                let lit = self.0[offset] & (1 << bit) != 0;
                pixels.extend(if lit { [228, 250, 255] } else { [8, 22, 32] });
            }
        }
        pixels
    }

    pub fn save_preview(&self, path: &Path) -> Result<()> {
        const SCALE: usize = 6;
        let mut encoder = png::Encoder::new(
            File::create(path)?,
            (WIDTH * SCALE) as u32,
            (HEIGHT * SCALE) as u32,
        );
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.rgb_pixels(SCALE))?;
        writer.finish()?;
        Ok(())
    }
}

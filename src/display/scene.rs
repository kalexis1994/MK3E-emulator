use super::{HEIGHT, WIDTH};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub layers: Vec<DrawingCommand>,
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Font {
    Small,
    Large,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "draw", rename_all = "snake_case", deny_unknown_fields)]
pub enum DrawingCommand {
    Clear {
        lit: bool,
    },
    Pixel {
        x: u16,
        y: u16,
        lit: bool,
    },
    Text {
        x: u16,
        y: u16,
        font: Font,
        text: String,
    },
    Line {
        x: u16,
        y: u16,
        to_x: u16,
        to_y: u16,
    },
    Rectangle {
        x: u16,
        y: u16,
        width: u16,
        height: u16,
    },
}

impl Scene {
    pub fn parse(source: &str) -> Result<Self> {
        let scene: Self = serde_json::from_str(source)?;
        scene.validate()?;
        Ok(scene)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(self.layers.len() <= 256, "Scene exceeds 256 layers");
        for (index, layer) in self.layers.iter().enumerate() {
            layer
                .validate()
                .with_context(|| format!("Layer {}", index + 1))?;
        }
        Ok(())
    }
}

fn validate_coordinates(x: u16, y: u16) -> Result<()> {
    ensure!(
        usize::from(x) < WIDTH && usize::from(y) < HEIGHT,
        "Point ({x}, {y}) outside display"
    );
    Ok(())
}

impl DrawingCommand {
    fn validate(&self) -> Result<()> {
        match *self {
            Self::Clear { .. } => Ok(()),
            Self::Pixel { x, y, .. } => validate_coordinates(x, y),
            Self::Line { x, y, to_x, to_y } => {
                validate_coordinates(x, y)?;
                validate_coordinates(to_x, to_y)
            }
            Self::Rectangle {
                x,
                y,
                width,
                height,
            } => {
                ensure!(
                    width >= 2 && height >= 2,
                    "Minimum rectangle size is 2 by 2"
                );
                ensure!(
                    usize::from(x) + usize::from(width) <= WIDTH
                        && usize::from(y) + usize::from(height) <= HEIGHT,
                    "Rectangle outside display"
                );
                Ok(())
            }
            Self::Text { x, y, ref text, .. } => {
                validate_coordinates(x, y)?;
                ensure!(
                    (1..=64).contains(&text.len())
                        && text.bytes().all(|byte| (32..=126).contains(&byte)),
                    "Use 1 to 64 printable ASCII characters"
                );
                Ok(())
            }
        }
    }
}

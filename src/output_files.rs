use anyhow::Result;
use keylab61_lab::{display::Scene, emulation::RenderedScene, firmware::ApplicationImage};
use std::{fs, path::Path};

pub fn write_scene_outputs(
    directory: &Path,
    image: &ApplicationImage,
    scene: &Scene,
    rendered: &RenderedScene,
) -> Result<()> {
    fs::create_dir_all(directory)?;
    rendered
        .frame
        .save_preview(&directory.join("display.png"))?;
    rendered
        .startup
        .save_preview(&directory.join("startup.png"))?;
    fs::write(directory.join("display.raw"), rendered.frame.bytes())?;
    write_json(directory, "scene.json", scene)?;
    write_json(directory, "map.json", &image.address_map())?;
    write_json(directory, "trace.json", &rendered.trace)
}

pub fn write_json(directory: &Path, file_name: &str, value: &impl serde::Serialize) -> Result<()> {
    fs::create_dir_all(directory)?;
    fs::write(directory.join(file_name), serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

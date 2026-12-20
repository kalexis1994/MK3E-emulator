use super::{
    cortex_m::{Processor, invoke, read_word},
    execution_trace::ExecutionTrace,
    reset_sequence::boot_to_main,
};
use crate::{
    display::{
        DrawingCommand, Font, Framebuffer, HEIGHT, Scene, WIDTH, decode_frame, startup_frame,
    },
    firmware::{ApplicationImage, memory_layout::*, routines::*},
};
use anyhow::{Result, ensure};

pub struct RenderedScene {
    pub startup: Framebuffer,
    pub frame: Framebuffer,
    pub trace: ExecutionTrace,
}

pub fn render_scene(image: &ApplicationImage, scene: &Scene) -> Result<RenderedScene> {
    scene.validate()?;
    let mut cpu = initialize_display(image)?;
    for layer in &scene.layers {
        draw_layer(&mut cpu, layer)?;
    }
    invoke(&mut cpu, PRESENT_FRAME, &[])?;
    let trace = std::mem::take(&mut cpu.get_data_mut().trace);
    let frame = decode_frame(&trace.transfers)?;
    let ram = cpu.mem_read_as_vec(FRAMEBUFFER.into(), frame.bytes().len())?;
    ensure!(ram == frame.bytes(), "SPI frame differs from display RAM");
    Ok(RenderedScene {
        startup: startup_frame(&trace.initialization)?,
        frame,
        trace,
    })
}

pub(super) fn initialize_display(image: &ApplicationImage) -> Result<Processor> {
    let mut cpu = boot_to_main(image)?;
    invoke(&mut cpu, START_PANEL, &[DISPLAY_ADAPTER])?;
    cpu.get_data_mut().trace.finish_initialization();
    invoke(&mut cpu, SELECT_UI_BUFFER, &[])?;
    invoke(&mut cpu, RESET_CLIPPING, &[DRAWING_CONTEXT])?;
    ensure!(
        read_word(&cpu, ACTIVE_BUFFER_POINTER)? == FRAMEBUFFER,
        "Framebuffer selection failed"
    );
    ensure!(
        read_word(&cpu, CLIP_DIMENSIONS)? == packed_pair(WIDTH as u16, HEIGHT as u16),
        "Clipping area mismatch"
    );
    Ok(cpu)
}

fn packed_pair(horizontal: u16, vertical: u16) -> u32 {
    u32::from(horizontal) | (u32::from(vertical) << 16)
}

fn move_cursor(cpu: &mut Processor, x: u16, y: u16) -> Result<()> {
    invoke(cpu, MOVE_CURSOR, &[DRAWING_CONTEXT, packed_pair(x, y)])
}

fn draw_layer(cpu: &mut Processor, layer: &DrawingCommand) -> Result<()> {
    match *layer {
        DrawingCommand::Clear { lit } => invoke(cpu, CLEAR_BITMAP, &[BITMAP, lit.into()]),
        DrawingCommand::Pixel { x, y, lit } => {
            invoke(cpu, WRITE_PIXEL, &[BITMAP, packed_pair(x, y), lit.into()])
        }
        DrawingCommand::Line { x, y, to_x, to_y } => {
            move_cursor(cpu, x, y)?;
            invoke(cpu, DRAW_LINE, &[DRAWING_CONTEXT, packed_pair(to_x, to_y)])
        }
        DrawingCommand::Rectangle {
            x,
            y,
            width,
            height,
        } => {
            move_cursor(cpu, x, y)?;
            invoke(
                cpu,
                DRAW_RECTANGLE,
                &[DRAWING_CONTEXT, packed_pair(width, height)],
            )
        }
        DrawingCommand::Text {
            x,
            y,
            font,
            ref text,
        } => {
            let font_index = match font {
                Font::Small => 0,
                Font::Large => 1,
            };
            cpu.mem_write(TEXT_SCRATCH.into(), text.as_bytes())?;
            cpu.mem_write(u64::from(TEXT_SCRATCH) + text.len() as u64, &[0])?;
            invoke(cpu, SELECT_FONT, &[DISPLAY_CONTEXT, font_index])?;
            move_cursor(cpu, x, y)?;
            invoke(
                cpu,
                DRAW_TEXT,
                &[DRAWING_CONTEXT, text.len() as u32, TEXT_SCRATCH],
            )
        }
    }
}

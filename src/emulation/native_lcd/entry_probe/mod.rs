//! Compare the autonomous guest with the stock encoder and a human observation.
mod machine;
use super::*;
use crate::emulation::{Rgb, board::initialize_board, board_profile::encode_lights};
use machine::{Scenario, run};
use sha2::{Digest, Sha256};

type Frame = [Rgb; 36];

// Independent of the guest's pad masks. Only positions and hues were observed.
// The numeric intensities come from the host preview request.
const OBSERVED: [(&[usize], &str, Rgb); 3] = [
    (&[1, 8], "purple", Rgb(60, 0, 60)),
    (&[4, 5], "cyan", Rgb(0, 60, 60)),
    (&[2, 3, 6, 7], "green", Rgb(0, 60, 0)),
];

fn reference_frames() -> [Frame; 3] {
    OBSERVED.map(|(pads, _, color)| {
        let mut frame = [Rgb::default(); 36];
        for &pad in pads {
            frame[28 + pad - 1] = color;
        }
        frame
    })
}

fn verify_sequence(frames: &[Frame], expected: &[Frame; 3]) -> Result<()> {
    ensure!(frames.len() == 6, "Expected exactly two complete cycles");
    for (index, frame) in frames.iter().enumerate() {
        ensure!(
            frame == &expected[index % 3],
            "Wrong LED frame at index {index}"
        );
    }
    Ok(())
}

pub fn check_entry_signal(image: &ApplicationImage) -> Result<Value> {
    let reference = image.bytes();
    let expected = reference_frames();
    for frame in &expected {
        let mut cpu = initialize_board(image)?;
        let stock = encode_lights(&mut cpu, frame)?;
        ensure!(
            stock["id_by_slot"] == json!(led_bus::ORDER.as_slice()),
            "Stock LED order differs"
        );
    }
    let mut runs = 0;
    for fill in [0xa5, 0x5a] {
        for control in [0, 2] {
            for mask in [0, 1] {
                let frames = run(
                    reference,
                    Scenario {
                        fill,
                        control,
                        mask,
                        ..Default::default()
                    },
                    0,
                )?;
                verify_sequence(&frames, &expected)?;
                runs += 1;
            }
        }
    }
    for (fault, channel_busy, status) in [
        (Fault::Clock, false, 1),
        (Fault::None, true, 1),
        (Fault::LedDma, false, 2),
    ] {
        let frames = run(
            reference,
            Scenario {
                fault,
                channel_busy,
                ..Default::default()
            },
            status,
        )?;
        ensure!(frames.is_empty(), "Fault produced a completed frame");
    }
    Ok(json!({
        "physical_stock_preview": {
            "source": "owner observation during host MIDI playback in DAW Program",
            "stages": OBSERVED.map(|(pads,hue,_)|json!({"pads":pads,"hue":hue})),
        },
        "stock_emulation":{"verified_grb_bits_per_frame":864,"distinct_frames":expected.len()},
        "entry_emulation":{
            "payload_sha256":format!("{:x}",Sha256::digest(machine::PROBE)),
            "start":"application reset vector", "successful_runs":runs, "frames_per_run":6,
            "completed_frames_on_fault":{"clock_timeout":0,"channel_busy":0,"dma_timeout":0},
            "dma_completion":"synthetic", "delay_iterations_per_frame":6000000,"wall_time_calibrated":false,
            "lcd_usb_midi_required":false
        },
        "loader_present":false,"physical_handoff_confirmed":false,"flash_ready":false
    }))
}

#[test]
fn require_two_ordered_cycles_and_no_other_lights() {
    let expected = reference_frames();
    let mut frames = expected.repeat(2);
    assert!(verify_sequence(&frames, &expected).is_ok());
    assert!(verify_sequence(&frames[..5], &expected).is_err());
    frames.swap(0, 1);
    assert!(verify_sequence(&frames, &expected).is_err());
    frames.swap(0, 1);
    frames[5][0] = Rgb(1, 0, 0);
    assert!(verify_sequence(&frames, &expected).is_err());
}

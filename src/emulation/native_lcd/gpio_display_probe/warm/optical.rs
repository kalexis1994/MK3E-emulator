//! Independent recognition in normalized monochrome page bytes, without PC or timing input.
use anyhow::{Result, ensure};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Sample {
    pub primask: u64,
    pub control: u64,
}

fn reference(sample: Sample) -> [u8; 64] {
    let mut expected = [0u8; 64];
    expected[..6].copy_from_slice(&[255, 255, 0, 126, 0, 60]);
    let m = [127, 2, 12, 2, 127];
    let p = [127, 9, 9, 9, 6];
    let digit = if sample.primask == 0 {
        [62, 81, 73, 69, 62]
    } else {
        [0, 66, 127, 64, 0]
    };
    let glyphs = [
        [127, 9, 25, 41, 70],
        [127, 9, 9, 9, 1],
        [0; 5],
        m,
        digit,
        [0; 5],
        if sample.control == 0 { m } else { p },
        [38, 73, 73, 73, 50],
        p,
    ];
    for (i, glyph) in glyphs.iter().enumerate() {
        expected[9 + i * 6..14 + i * 6].copy_from_slice(glyph);
    }
    expected[63] = 90;
    expected
}

fn identify(page: &[u8]) -> Option<Sample> {
    if page.len() != 128 {
        return None;
    }
    let (left, right) = page.split_at(64);
    if !left.iter().zip(right).all(|(a, b)| *a == !*b) {
        return None;
    }
    for control in [0, 2] {
        for primask in [0, 1] {
            let sample = Sample { primask, control };
            if left == reference(sample) {
                return Some(sample);
            }
        }
    }
    None
}

pub(super) fn transition(before: &[u8], after: &[u8]) -> Option<Sample> {
    // Both independent halves must change from a known, unmarked baseline.
    let sample = identify(after)?;
    (before.len() == 128
        && identify(before).is_none()
        && before[..64] != after[..64]
        && before[64..] != after[64..]
        && before[127] != after[127])
        .then_some(sample)
}

pub(super) fn controls(before: &[u8], after: &[u8]) -> Result<Value> {
    ensure!(
        transition(before, before).is_none() && transition(after, after).is_none(),
        "Stationary marker"
    );
    let mut mixed = before.to_vec();
    let mut earliest = None;
    // Existing matching pixels can make a prefix look complete.
    for prefix in 1..=after.len() {
        mixed[prefix - 1] = after[prefix - 1];
        if transition(before, &mixed).is_some() {
            earliest = Some(prefix);
            break;
        }
    }
    for bit in 0..1024 {
        let mut corrupted = after.to_vec();
        corrupted[bit / 8] ^= 1 << (bit % 8);
        ensure!(
            transition(before, &corrupted).is_none(),
            "Accepted flipped bit {bit}"
        );
    }
    ensure!(earliest == Some(128), "Unexpected half-marker match");
    for mut solid in [[0; 128], [255; 128]] {
        let original = solid;
        for i in 0..128 {
            solid[i] = after[i];
            ensure!(
                transition(&original, &solid).is_some() == (i == 127),
                "Premature stripe on uniform background"
            );
        }
    }
    Ok(json!({
        "solid_backgrounds_checked":2,
        "unchanged_baseline_accepted":false,
        "stale_stripe_accepted":false,
        "single_bit_corruptions_rejected":1024,
        "first_matching_pixel_prefix_bytes":earliest
    }))
}

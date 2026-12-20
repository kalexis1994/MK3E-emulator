//! Compare the visible table with the reference application's 48-word layout.
//! A match is necessary for this profile, never a claim of device compatibility.
use super::{APPLICATION_START, hex};
use crate::firmware::memory_layout::{FLASH_PAGES, SRAM};
use anyhow::{Result, ensure};
use serde_json::{Value, json};

const VECTOR_COUNT: usize = 48;
const NMI: usize = 2;
const HARD_FAULT: usize = 3;

pub(super) fn compare(payload: &[u8], reference: &[u8]) -> Result<Value> {
    let bytes = VECTOR_COUNT * 4;
    ensure!(
        payload.len() >= bytes && reference.len() >= bytes,
        "Truncated vector window"
    );
    let word = |data: &[u8], index: usize| {
        u32::from_le_bytes(data[4 * index..4 * index + 4].try_into().unwrap()) as u64
    };
    let end = APPLICATION_START
        .checked_add(payload.len() as u64)
        .ok_or_else(|| anyhow::anyhow!("Image size overflow"))?;
    let executable = APPLICATION_START + bytes as u64..end;
    let handler = |value: u64| value & 1 == 1 && executable.contains(&(value & !1));
    let invalid: Vec<_> = (1..VECTOR_COUNT)
        .filter(|&index| {
            let value = word(payload, index);
            if word(reference, index) == 0 {
                value != 0
            } else {
                !handler(value)
            }
        })
        .collect();
    Ok(json!({
        "bytes":payload.len(),
        "end_exclusive":hex(end),
        "below_modeled_storage":end<=FLASH_PAGES.end,
        "stack":hex(word(payload,0)),
        "matches_reference_stack":word(payload,0)==SRAM.end,
        "reset":hex(word(payload,1)),
        "reset_in_image_and_thumb":handler(word(payload,1)),
        "word_at_nmi":hex(word(payload,NMI)),
        "word_at_hard_fault":hex(word(payload,HARD_FAULT)),
        "vector_slots_incompatible_with_reference_layout":invalid,
    }))
}

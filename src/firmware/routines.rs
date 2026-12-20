//! Each address has one definition for execution, tracing and inspection.
use serde::Serialize;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
pub struct Routine {
    pub name: &'static str,
    pub address: u64,
}

macro_rules! register_routines {
    ($($name:ident = $address:literal),+ $(,)?) => {
        $(pub const $name: Routine = Routine {name: stringify!($name), address: $address};)+
        pub const ROUTINES: &[Routine] = &[$($name),+];
    };
}

register_routines! {
    RESET = 0x0800_8DC0,
    SET_VECTOR_TABLE = 0x0800_85AC,
    RUN_CONSTRUCTORS = 0x0802_EA74,
    MAIN = 0x0800_81D4,
    MAIN_LOOP = 0x0800_8238,
    START_SCHEDULER = 0x0801_540C,
    POLL_TIMED_TASKS = 0x0801_5284,
    REPEAT_SCHEDULER_PASS = 0x0801_541A,
    DELAY = 0x0800_FE50,
    READ_GPIO = 0x0801_102C,
    WRITE_GPIO = 0x0801_1038,
    WRITE_SPI = 0x0801_2C08,

    SCAN_BUTTONS = 0x0800_9340,
    EMIT_BUTTON_CHANGE = 0x0800_9034,
    SCAN_ENCODERS = 0x0800_99B0,
    SAMPLE_ENCODER_PHASE = 0x0800_9828,
    DISPATCH_PANEL_EVENT = 0x0802_C486,
    HANDLE_BUTTON_PRESS = 0x0802_71AC,
    HANDLE_BUTTON_RELEASE = 0x0802_56C0,
    HANDLE_ENCODER_TURN = 0x0802_4754,

    CONSTRUCT_PANEL = 0x0800_9728,
    START_PANEL = 0x0800_96C8,
    INITIALIZE_PANEL = 0x0800_9624,
    SEND_DATA = 0x0800_94CC,
    SEND_COMMAND = 0x0800_9516,
    PACK_COMMAND = 0x0800_9598,
    SEND_PAGES = 0x0800_95B8,
    BIND_FRAMEBUFFER = 0x0800_9714,
    REFRESH_PANEL = 0x0800_9718,
    SELECT_UI_BUFFER = 0x0801_72C4,
    GET_UI_BUFFER = 0x0802_BEDE,

    SELECT_FONT = 0x0802_BEE4,
    MOVE_CURSOR = 0x0802_BF10,
    RESET_CLIPPING = 0x0802_BF44,
    CLEAR_BITMAP = 0x0802_C290,
    PRESENT_FRAME = 0x0802_C2A4,
    WRITE_PIXEL = 0x0802_C594,
    READ_GLYPH_METRICS = 0x0802_C840,
    CHECK_OUTSIDE_CLIP = 0x0802_C920,
    DRAW_POINT = 0x0802_C964,
    DRAW_LINE = 0x0802_C9C8,
    DRAW_RECTANGLE = 0x0802_CB86,
    DRAW_GLYPH = 0x0802_D0F2,
    DRAW_TEXT = 0x0802_DE18,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firmware::memory_layout::FLASH_PAGES;
    use std::collections::HashSet;

    #[test]
    fn routine_addresses_are_unique_and_thumb_aligned() {
        let mut registered = HashSet::new();
        for routine in ROUTINES {
            assert!(
                registered.insert(routine.address),
                "Duplicate address for {}",
                routine.name
            );
            assert!(FLASH_PAGES.contains(&routine.address));
            assert_eq!(routine.address % 2, 0);
        }
    }
}

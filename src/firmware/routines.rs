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

    MUSICAL_TRIGGER = 0x0801_732C,
    MUSICAL_COMPARE_ONE = 0x0801_733C,
    MUSICAL_COMPARE_TWO = 0x0801_734C,
    MUSICAL_COMPARE_THREE = 0x0801_736C,
    ARPEGGIATOR_COMPARE = 0x0801_735C,
    ADVANCE_ARPEGGIATOR = 0x0801_BEFC,

    READ_SETTINGS = 0x0800_C9A2,
    SAVE_SETTINGS = 0x0800_C9B0,
    ERASE_SETTINGS_PAGE = 0x0801_0DF4,
    PROGRAM_FLASH_PAIR = 0x0801_0D8C,
    LOAD_PROGRAM = 0x0801_77E0,
    LOAD_BUILT_IN_PROGRAM = 0x0801_7714,
    PREPARE_PROGRAM_RECORD = 0x0801_754A,
    RESOLVE_USER_PROGRAM_ADDRESS = 0x0801_63AC,
    CREATE_DEFAULT_PROGRAM = 0x0801_7654,
    RESOLVE_OUTPUT_CHANNEL = 0x0802_2E80,

    USB_RESET = 0x0800_FB60,
    USB_SETUP = 0x0800_FAB4,
    USB_IN_COMPLETE = 0x0800_FB3C,
    USB_OUT_RECEIVED = 0x0800_FAC8,
    POLL_USB_MIDI = 0x0800_BF74,
    TRANSMIT_USB = 0x0801_1D1C,

    ADC_DMA_INTERRUPT = 0x0800_83C0,
    HANDLE_TIMER_PERIOD = 0x0800_EB84,
    SELECT_ADC_BANK = 0x0800_EB18,
    READ_PAD_TIME = 0x0800_EB04,
    FILTER_PAD_PRESSURE = 0x0800_D63C,
    FILTER_PADS = 0x0800_D718,
    DISPATCH_ANALOG_SAMPLES = 0x0800_DA88,

    SAMPLE_MODEL_PINS = 0x0800_E978,
    CONFIGURE_KEY_SCANNER = 0x0800_9FC8,
    SAMPLE_KEY_ROW = 0x0800_A560,
    DECODE_61_KEYS = 0x0800_9C22,
    PROCESS_KEY_CONTACTS = 0x0800_A220,

    QUEUE_SERIAL_BYTES = 0x0800_ED58,
    START_SERIAL_DMA = 0x0800_EC9C,
    SERVICE_MIDI_TX = 0x0800_BE9C,
    FINISH_SERIAL_DMA = 0x0800_EDB8,

    SET_LIGHT_RGB = 0x0801_80C0,
    SCALE_PAD_BRIGHTNESS = 0x0801_815C,
    DISPATCH_CHANGED_LIGHTS = 0x0801_7FA8,
    ROUTE_LIGHT_BY_ID = 0x0800_E1C4,
    STORE_LIGHT_RGB = 0x0800_E052,

    SCAN_BUTTONS = 0x0800_9340,
    EMIT_BUTTON_CHANGE = 0x0800_9034,
    FIND_ENCODER_HISTORY = 0x0801_8DF4,
    ENCODER_HISTORY_FULL = 0x0801_8E78,
    ACCUMULATE_ENCODER_PHASES = 0x0801_8EC8,
    ACCELERATE_ENCODER = 0x0801_8F30,
    SCAN_ENCODERS = 0x0800_99B0,
    SAMPLE_ENCODER_PHASE = 0x0800_9828,
    DISPATCH_PANEL_EVENT = 0x0802_C484,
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

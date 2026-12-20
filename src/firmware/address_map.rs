use super::{ApplicationImage, memory_layout::*, routines::ROUTINES};
use serde_json::{Value, json};

impl ApplicationImage {
    pub fn address_map(&self) -> Value {
        let words = |range: std::ops::Range<u64>| {
            range
                .step_by(4)
                .map(|address| format!("0x{:08X}", self.word_at(address)))
                .collect::<Vec<_>>()
        };
        json!({
            "member": self.member_name,
            "payload_sha256": super::application_image::APPLICATION_SHA256,
            "payload_size": self.payload.len(),
            "tempo_timer":TEMPO_TIMER, "musical_counter":MUSICAL_COUNTER,
            "user_program_addresses":USER_PROGRAM_ADDRESSES, "user_program_storage":USER_PROGRAM_STORAGE,
            "current_program":CURRENT_PROGRAM,"settings_storage_context":SETTINGS_STORAGE_CONTEXT,
            "settings_storage": (FLASH_PAGES.end..FLASH_END),
            "application_start": APPLICATION_START, "sram": SRAM, "framebuffer": FRAMEBUFFER,
            "initialized_data": INITIALIZED_DATA, "zeroed_data": ZEROED_DATA,
            "display_adapter": DISPLAY_ADAPTER, "bitmap": BITMAP, "drawing_context": DRAWING_CONTEXT,
            "initial_data_source": INITIAL_DATA_SOURCE, "startup_buffer": STARTUP_BUFFER,
            "key_scanner": KEY_SCANNER,"adc_samples":ADC_SAMPLES,"analog_matrix":ANALOG_MATRIX,
            "usb_controller":USB_CONTROLLER,"performance_timer":PERFORMANCE_TIMER,
            "light_routing_table": LIGHT_ROUTING_TABLE,
            "requested_light_colors": REQUESTED_LIGHT_COLORS,
            "dispatched_light_colors": DISPATCHED_LIGHT_COLORS,
            "encoder_history": ENCODER_HISTORY,
            "encoder_descriptors": ENCODER_DESCRIPTORS,
            "switch_descriptors": SWITCH_DESCRIPTORS, "switch_stride": SWITCH_STRIDE,
            "routines": ROUTINES, "vectors": words(APPLICATION_START..APPLICATION_START + 48 * 4),
            "constructors": words(CONSTRUCTOR_TABLE)
        })
    }
}

//! Compare the observability of the first application instruction with a later
//! stock boot. These are independent experiments, with no modeled loader.
mod logo_usb;
pub(crate) use logo_usb::compare_display_usb;
mod reset_flags;

use super::early_entry;
use crate::firmware::ApplicationImage;
use anyhow::Result;
use serde_json::{Value, json};

pub fn inspect_entry_observations(image: &ApplicationImage) -> Result<Value> {
    Ok(json!({
        "source":"unicorn",
        "first_instruction":early_entry::first_instruction::compare(image)?,
        "stock_reset_flags":reset_flags::compare(image)?,
        "logo_direct_boot":logo_usb::compare(image)?,
        "physical_application_entry":null,
        "physical_reset_cause":null,
        "loader_executed":false
    }))
}

//! Offline replay from application reset to the first USB pull-up request.
mod clock_fault;
mod estimate;
mod observer;

use super::{cortex_m::create_processor, lcd_trace, port_pulse, reset_sequence::boot_on};
use crate::firmware::ApplicationImage;
use anyhow::{Result, ensure};
use serde_json::{Value, json};

fn stalled_display(image: &ApplicationImage) -> Result<Value> {
    let mut cpu = create_processor(image)?;
    let observed = observer::install(&mut cpu)?;
    let cpu = boot_on(cpu, image, false)?;
    let Err(error) = lcd_trace::run_from_main(cpu, true) else {
        anyhow::bail!("Unexpected success with stalled SPI");
    };
    let data = observed.borrow();
    ensure!(
        error.to_string().contains("SPI status budget exhausted") && !data.attached,
        "Unexpected stalled display outcome: {error}"
    );
    Ok(
        json!({"stop":"spi_poll_budget","instructions":data.instructions,
        "timer_entries":data.timer_entries,"lcd_bytes":data.lcd_bytes,"attached":data.attached}),
    )
}

pub fn boot_timeline(image: &ApplicationImage) -> Result<Value> {
    let mut cpu = create_processor(image)?;
    let observed = observer::install(&mut cpu)?;
    let cpu = boot_on(cpu, image, false)?;
    lcd_trace::run_from_main(cpu, false)?;
    let data = observed.borrow();
    data.verify()?;
    Ok(json!({
        "source": "unicorn",
        "loader_present": false,
        "physical_application_entry": null,
        "stock":*data,
        "estimates":estimate::scenarios(&data)?,
        "single_timeout":clock_fault::replay(image,false)?,
        "double_timeout":clock_fault::replay(image,true)?,
        "stalled_display":stalled_display(image)?,
        "rf08":port_pulse::entry_timeline(image)?
    }))
}

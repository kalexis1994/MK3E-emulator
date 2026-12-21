//! Compare the very same host reads after a bus reset and after fresh guest entry.
use super::*;

fn reconnect(cpu: &mut Cpu<'_>) -> Result<()> {
    usb::reset(cpu)?;
    ensure!(read(cpu, [0, 5, 37, 0, 0, 0, 0, 0])?.is_empty());
    ensure!(word(cpu, 0x4000_5c4c)? == 0xa5);
    // Request types and lengths from the manual boot pair. These are host inputs,
    // not observations of the experimental application on the keyboard.
    ensure!(read(cpu, [128, 6, 0, 1, 0, 0, 18, 0])? == DEVICE);
    ensure!(usb::transact(cpu, [128, 6, 0, 6, 0, 0, 10, 0], 8)?.is_none());
    ensure!(read(cpu, [128, 6, 0, 3, 0, 0, 0, 1])? == [4, 3, 9, 4]);
    // Optional OS descriptor probe, independent of any Windows cache.
    ensure!(usb::transact(cpu, [128, 6, 0xee, 3, 0, 0, 18, 0], 8)?.is_none());
    ensure!(read(cpu, [128, 6, 0, 2, 0, 0, 18, 0])? == CONFIG);
    ensure!(read(cpu, [0, 9, 1, 0, 0, 0, 0, 0])?.is_empty());
    Ok(())
}

fn marker_pair(cpu: &mut Cpu<'_>) -> Result<[String; 2]> {
    reconnect(cpu)?;
    Ok([label(cpu, 3)?, label(cpu, 3)?])
}

pub(super) fn run(reset: u64) -> Result<Value> {
    let mut running = machine::boot(reset, 2, 1, true, false)?;
    let before = marker_pair(&mut running)?;
    let bus_only = marker_pair(&mut running)?;
    let mut fresh = machine::boot(reset, 2, 1, true, false)?;
    let restarted = marker_pair(&mut fresh)?;
    ensure!(before == ["RF05-01-02-00-0001", "RF05-01-02-00-0002"]);
    ensure!(bus_only == ["RF05-01-02-00-0003", "RF05-01-02-00-0004"]);
    ensure!(restarted == before);
    Ok(json!({
        "before":before, "after_usb_reset":bus_only, "after_fresh_entry":restarted,
        "qualifier_stalled":true, "os_string_stalled":true,
        "hardware_reset_observed":null
    }))
}

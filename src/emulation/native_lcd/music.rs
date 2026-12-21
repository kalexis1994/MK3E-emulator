//! MIDI and RGB observation on the native ARM model.
use super::*;
#[cfg(test)]
#[path = "music_tests.rs"]
mod tests;
use crate::emulation::{PanelLights, Rgb};

const ISTR: u64 = 0x4000_5c44;
const PMA: u64 = 0x4000_9800;

pub(super) fn contacts(cpu: &mut Cpu<'_>, key: u8, first: bool, second: bool) -> Result<()> {
    ensure!(key < 61, "Invalid key");
    let row = [4, 2, 0, 12, 10, 8, 6, 14][key as usize / 8];
    let bit = 1u16 << [8, 6, 5, 4, 3, 2, 1, 0][key as usize % 8];
    let rows = &mut cpu.get_data_mut().contacts;
    for (slot, closed) in [(row, first), (row + 1, second)] {
        if closed {
            rows[slot] |= bit;
        } else {
            rows[slot] &= !bit;
        }
    }
    Ok(())
}

fn complete(cpu: &mut Cpu<'_>, direction: u32) -> Result<()> {
    cpu.mem_write(ISTR, &(0x8002 | direction).to_le_bytes())?;
    ensure!(interrupt::usb(cpu)?, "EP2 IRQ unavailable");
    ensure!(
        cpu.get_data().ep2 & 0x8080 == 0,
        "EP2 completion not acknowledged"
    );
    cpu.mem_write(ISTR, &[0; 4])?;
    interrupt::service(cpu)
}

fn receive(cpu: &mut Cpu<'_>) -> Result<Vec<[u8; 4]>> {
    let ep = cpu.get_data().ep2;
    if ep & 0x30 != 0x30 {
        return Ok(vec![]);
    }
    let descriptor = word(cpu, PMA + 16)?;
    let size = (descriptor >> 16) as usize;
    ensure!(
        descriptor & 0xffff == 320 && (4..=64).contains(&size) && size.is_multiple_of(4),
        "Bad MIDI IN"
    );
    let data = cpu.mem_read_as_vec(PMA + 320, size)?;
    cpu.get_data_mut().ep2 = (ep ^ 0x50) | 0x80;
    complete(cpu, 0)?;
    Ok(data.as_chunks::<4>().0.to_vec())
}

fn send(cpu: &mut Cpu<'_>, data: &[u8]) -> Result<()> {
    let ep = cpu.get_data().ep2;
    ensure!(
        ep & 0x370f == 0x3002 && data.len() <= 64 && word(cpu, PMA + 20)? == 0x8400_0180,
        "Bad MIDI OUT"
    );
    cpu.mem_write(PMA + 384, data)?;
    cpu.mem_write(
        PMA + 20,
        &(0x8400_0180 | ((data.len() as u32) << 16)).to_le_bytes(),
    )?;
    cpu.get_data_mut().ep2 = (ep ^ 0x5000) | 0x8000;
    complete(cpu, 16)
}

fn lights(cpu: &Cpu<'_>) -> Result<PanelLights> {
    let raw = cpu.mem_read_as_vec(LED_PLANES, 36)?;
    let planes = raw.as_chunks::<2>().0;
    let colors: [Rgb; 12] = std::array::from_fn(|lamp| {
        let mut rgb = [0; 3];
        for (idx, pair) in planes.iter().enumerate() {
            if u16::from_le_bytes(*pair) & (1 << lamp) != 0 {
                rgb[idx % 3] |= 1 << (idx / 3);
            }
        }
        Rgb(rgb[0], rgb[1], rgb[2])
    });
    let wire = cpu.get_data().led_colors.context("No LED DMA frame")?;
    ensure!(
        wire[24..] == colors && wire[..24].iter().all(|p| *p == Rgb::default()),
        "DMA colors disagree with lamp planes"
    );
    Ok(PanelLights::with_native_lamps(wire[24..].try_into()?))
}

impl NativeTerminal {
    pub fn lights(&self) -> Result<PanelLights> {
        lights(&self.cpu)
    }

    pub fn bus_reset(&mut self) -> Result<()> {
        usb::reset(&mut self.cpu)?;
        self.configured = false;
        self.render()
    }

    /// Advance the simulated timer while all input levels stay unchanged.
    pub fn advance_ms(&mut self, ms: u16) -> Result<()> {
        self.connect()?;
        for _ in 0..ms {
            self.tick()?;
        }
        Ok(())
    }

    pub fn set_key(&mut self, key: u8, down: bool, travel_ms: u8) -> Result<()> {
        ensure!(key < 61, "Key index must be 0 through 60");
        self.connect()?;
        if down && travel_ms != 0 {
            contacts(&mut self.cpu, key, true, false)?;
            self.advance_ms(travel_ms.into())?;
        }
        contacts(&mut self.cpu, key, down, down)?;
        self.tick()
    }

    pub fn midi_in(&mut self) -> Result<Vec<[u8; 4]>> {
        self.connect()?;
        let events = receive(&mut self.cpu)?;
        self.render()?;
        Ok(events)
    }

    pub fn midi_out(&mut self, events: &[[u8; 4]]) -> Result<()> {
        ensure!(
            (1..=16).contains(&events.len()),
            "MIDI transaction has 1..16 events"
        );
        self.connect()?;
        send(&mut self.cpu, events.as_flattened())?;
        self.render()
    }
}

pub(super) fn check(cpu: &mut Cpu<'_>) -> Result<Value> {
    usb::enumerate(cpu)?;
    interrupt::tick(cpu)?;
    contacts(cpu, 24, true, false)?;
    contacts(cpu, 25, true, false)?;
    for _ in 0..10 {
        interrupt::tick(cpu)?;
    }
    contacts(cpu, 24, true, true)?;
    contacts(cpu, 25, true, true)?;
    interrupt::tick(cpu)?;
    send(cpu, &[9, 0x99, 40, 127])?;
    ensure!(
        lights(cpu)?.pads()[0] == Rgb(0, 63, 63),
        "Pad feedback missing"
    );
    usb::unlink(cpu)?;
    let on = receive(cpu)?;
    ensure!(
        on == [[9, 144, 60, 88], [9, 144, 61, 74]],
        "Unexpected chord {on:?}"
    );
    contacts(cpu, 24, false, false)?;
    contacts(cpu, 25, false, false)?;
    interrupt::tick(cpu)?;
    let off = receive(cpu)?;
    ensure!(
        off == [[8, 128, 60, 0], [8, 128, 61, 0]],
        "Missing note off"
    );
    ensure!(
        lights(cpu)?.pads()[0] == Rgb(0, 63, 63),
        "Unlink cleared MIDI lights"
    );
    usb::reset(cpu)?;
    ensure!(lights(cpu)? == PanelLights::default(), "Stale lamp state");
    Ok(
        json!({"midi_out":2,"midi_in":130,"cable":0,"channel":1,"note_on":on,"note_off":off,
        "survived_small_unlink":true,"lamps":{"soft_keys":4,"pads":8,"bits_per_channel":6,"physical_driver_verified":false}}),
    )
}
